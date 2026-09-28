use crate::error::Error;
use crate::types::{
    KeysetDetail, MeltPreviewResponse, MeltQuoteResponse, MeltResult, ServiceHealth, TokenBalance,
};

use ehash_iroh::IrohClient;
use iroh::EndpointId;
use tokio::io::{AsyncBufReadExt, BufReader};

/// Connection to an ehash mint over Iroh P2P using JSON-newline RPC.
pub struct MintConnection {
    client: Option<IrohClient>,
    node_id: String,
    connected: bool,
}

impl MintConnection {
    pub fn new(node_id: String) -> Self {
        Self {
            client: None,
            node_id,
            connected: false,
        }
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// Create an IrohClient and validate the node_id.
    pub async fn connect(&mut self) -> Result<(), Error> {
        tracing::info!(node_id = %self.node_id, "Creating IrohClient for mint connection");

        let client = IrohClient::new()
            .await
            .map_err(|e| Error::Connection(format!("Failed to create IrohClient: {e}")))?;

        // Validate the node_id parses as an EndpointId.
        let _: EndpointId = self
            .node_id
            .parse()
            .map_err(|e| Error::Connection(format!("Invalid mint node_id '{}': {e}", self.node_id)))?;

        tracing::info!(
            client_id = %client.id(),
            target_node_id = %self.node_id,
            "IrohClient created for mint, connection ready"
        );

        self.client = Some(client);
        self.connected = true;
        Ok(())
    }

    /// Send a JSON-newline RPC request and read the response.
    async fn rpc_call(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, Error> {
        let client = self
            .client
            .as_ref()
            .ok_or_else(|| Error::Connection("Not connected".to_string()))?;

        let endpoint_id: EndpointId = self
            .node_id
            .parse()
            .map_err(|e| Error::Connection(format!("Invalid mint node_id: {e}")))?;

        let conn = client
            .connect(endpoint_id)
            .await
            .map_err(|e| Error::Daemon(format!("Iroh connection to mint failed: {e}")))?;

        let (mut send, recv) = conn
            .open_bi()
            .await
            .map_err(|e| Error::Daemon(format!("Failed to open bidi stream to mint: {e}")))?;

        // Build request JSON line
        let request = serde_json::json!({
            "method": method,
            "params": params,
        });
        let mut bytes =
            serde_json::to_vec(&request).map_err(|e| Error::Serialization(e.to_string()))?;
        bytes.push(b'\n');

        send.write_all(&bytes)
            .await
            .map_err(|e| Error::Daemon(format!("Failed to write request to mint: {e}")))?;
        send.finish()
            .map_err(|e| Error::Daemon(format!("Failed to finish send stream: {e}")))?;

        // Read response line
        let mut reader = BufReader::new(recv);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .await
            .map_err(|e| Error::Daemon(format!("Failed to read response from mint: {e}")))?;

        if line.is_empty() {
            return Err(Error::Daemon("Empty response from mint".to_string()));
        }

        let response: serde_json::Value = serde_json::from_str(line.trim())?;

        // NUT-00 compliant error format
        if let Some(detail) = response.get("detail") {
            let code = response.get("code").and_then(|c| c.as_u64()).unwrap_or(0);
            return Err(Error::Daemon(format!("Mint error ({}): {}", code, detail)));
        }
        // Legacy error format fallback
        if let Some(err) = response.get("error") {
            return Err(Error::Daemon(format!("Mint RPC error: {}", err)));
        }

        Ok(response)
    }

    /// Query token balance from the mint.
    pub async fn get_balance(&self) -> Result<TokenBalance, Error> {
        let response = self.rpc_call("get_balance", serde_json::json!({})).await?;
        let result = response
            .get("result")
            .cloned()
            .unwrap_or(response.clone());
        let balance: ehash_iroh::TokenBalance = serde_json::from_value(result).map_err(|e| {
            Error::Serialization(format!("Failed to deserialize TokenBalance: {e}"))
        })?;
        Ok(balance.into())
    }

    /// Query keyset states from the mint.
    pub async fn get_keyset_states(&self) -> Result<Vec<KeysetDetail>, Error> {
        let response = self
            .rpc_call("get_keyset_states", serde_json::json!({}))
            .await?;
        let result = response
            .get("result")
            .cloned()
            .unwrap_or(response.clone());
        serde_json::from_value(result).map_err(|e| {
            Error::Serialization(format!("Failed to deserialize keyset states: {e}"))
        })
    }

    /// Create a melt quote for redeeming ehash tokens.
    pub async fn create_melt_quote(
        &self,
        keyset_id: &str,
        amount: u64,
        bolt11: &str,
    ) -> Result<MeltQuoteResponse, Error> {
        let params = serde_json::json!({
            "keyset_id": keyset_id,
            "amount": amount,
            "bolt11": bolt11,
        });
        let response = self.rpc_call("create_melt_quote", params).await?;
        let result = response
            .get("result")
            .cloned()
            .unwrap_or(response.clone());
        serde_json::from_value(result).map_err(|e| {
            Error::Serialization(format!("Failed to deserialize MeltQuoteResponse: {e}"))
        })
    }

    /// Execute a previously created melt quote.
    pub async fn execute_melt(&self, quote_id: &str) -> Result<MeltResult, Error> {
        let params = serde_json::json!({
            "quote_id": quote_id,
        });
        let response = self.rpc_call("execute_melt", params).await?;
        let result = response
            .get("result")
            .cloned()
            .unwrap_or(response.clone());
        serde_json::from_value(result).map_err(|e| {
            Error::Serialization(format!("Failed to deserialize MeltResult: {e}"))
        })
    }

    /// Preview melt fees and expected output.
    pub async fn melt_preview(
        &self,
        keyset_id: &str,
        amount: u64,
    ) -> Result<MeltPreviewResponse, Error> {
        let params = serde_json::json!({
            "keyset_id": keyset_id,
            "amount": amount,
        });
        let response = self.rpc_call("melt_preview", params).await?;
        let result = response
            .get("result")
            .cloned()
            .unwrap_or(response.clone());
        serde_json::from_value(result).map_err(|e| {
            Error::Serialization(format!("Failed to deserialize MeltPreviewResponse: {e}"))
        })
    }

    /// Check mint service health.
    pub async fn health_check(&self) -> Result<ServiceHealth, Error> {
        let response = self
            .rpc_call("health_check", serde_json::json!({}))
            .await?;
        let result = response
            .get("result")
            .cloned()
            .unwrap_or(response.clone());
        serde_json::from_value(result).map_err(|e| {
            Error::Serialization(format!("Failed to deserialize ServiceHealth: {e}"))
        })
    }

    /// Disconnect from the mint and release resources.
    pub fn disconnect(&mut self) {
        tracing::info!(node_id = %self.node_id, "Disconnecting from mint");
        self.client = None;
        self.connected = false;
    }
}

// --- UniFFI exported free functions ---

#[uniffi::export]
pub fn mint_get_balance(mint_node_id: String) -> Result<TokenBalance, Error> {
    crate::android_init::runtime().block_on(async {
        let mut conn = MintConnection::new(mint_node_id);
        conn.connect().await?;
        conn.get_balance().await
    })
}

#[uniffi::export]
pub fn mint_health_check(mint_node_id: String) -> Result<ServiceHealth, Error> {
    crate::android_init::runtime().block_on(async {
        let mut conn = MintConnection::new(mint_node_id);
        conn.connect().await?;
        conn.health_check().await
    })
}

#[uniffi::export]
pub fn mint_create_melt_quote(
    mint_node_id: String,
    keyset_id: String,
    amount: u64,
    bolt11: String,
) -> Result<MeltQuoteResponse, Error> {
    crate::android_init::runtime().block_on(async {
        let mut conn = MintConnection::new(mint_node_id);
        conn.connect().await?;
        conn.create_melt_quote(&keyset_id, amount, &bolt11).await
    })
}
