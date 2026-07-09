//! Trait abstraction over the mint transport layer.
//!
//! All communication with the mint uses Iroh (JSON-newline over QUIC).
//! HTTP transport has been removed — Iroh is the only transport.

use async_trait::async_trait;

use ehash_cli::client::Quote;
use ehash_cli::melt::{
    KeysetLifecycleInfo, MeltExecuteResponse, MeltPreviewResponse, MeltQuoteResponse,
    ProofForMelt, TrancheConfigResponse,
};
use ehash_cli::wallet::Wallet;
use ehash_cli::QuoteState;

/// Trait abstracting mint API transport.
///
/// Covers all mint RPC methods used by the wallet task.
#[async_trait]
pub trait MintTransportClient: Send + Sync {
    /// Fetch keyset lifecycle info from the mint.
    async fn get_keysets_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>, String>;

    /// Fetch tranche configuration from the mint.
    async fn get_tranches(&self) -> Result<TrancheConfigResponse, String>;

    /// Query quotes by wallet pubkey with optional unit and state filter.
    async fn query_quotes_by_pubkey(
        &self,
        wallet: &Wallet,
        unit: Option<&str>,
        state: QuoteState,
    ) -> Result<Vec<Quote>, String>;

    /// Create a melt quote for converting ehash tokens to Lightning.
    async fn create_melt_quote(
        &self,
        keyset_id: &str,
        amount: u64,
        invoice: &str,
    ) -> Result<MeltQuoteResponse, String>;

    /// Execute a melt operation with the given proofs.
    async fn execute_melt(
        &self,
        quote_id: &str,
        proofs: Vec<ProofForMelt>,
    ) -> Result<MeltExecuteResponse, String>;

    /// Preview a melt operation (get sat conversion rate).
    async fn melt_preview(
        &self,
        keyset_id: &str,
        amount: u64,
    ) -> Result<MeltPreviewResponse, String>;

    /// Get all keysets from the mint (NUT-02 response as JSON).
    async fn get_keysets(&self) -> Result<serde_json::Value, String>;

    /// Get keys for a specific keyset (NUT-01 response as JSON).
    async fn get_keyset_keys(&self, keyset_id: &str) -> Result<serde_json::Value, String>;

    /// Mint tokens from a paid quote (NUT-04 request/response as JSON).
    async fn mint_tokens(&self, request: serde_json::Value) -> Result<serde_json::Value, String>;

    /// Swap proofs at the mint (NUT-03 request/response as JSON).
    async fn swap(&self, request: serde_json::Value) -> Result<serde_json::Value, String>;

    /// Get a mint quote by ID.
    async fn get_mint_quote(&self, quote_id: &str) -> Result<serde_json::Value, String>;

    /// Get the mint node ID for building iroh:// provenance URLs.
    fn mint_node_id(&self) -> &str;
}

// ---------------------------------------------------------------------------
// Iroh (P2P) implementation — JSON-newline over QUIC bidi streams
// ---------------------------------------------------------------------------

use ehash_iroh::{EndpointId, IrohClient};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::OnceCell;

/// Iroh-based P2P mint transport using JSON-newline over bidi streams.
pub struct IrohMintTransport {
    endpoint_id: EndpointId,
    client: OnceCell<IrohClient>,
    /// The mint node ID string (exposed for building iroh:// URLs).
    pub mint_node_id: String,
}

impl IrohMintTransport {
    /// Create a new Iroh transport targeting the given mint node.
    pub fn new(endpoint_id: EndpointId, mint_node_id: String) -> Self {
        Self {
            endpoint_id,
            client: OnceCell::new(),
            mint_node_id,
        }
    }

    /// Parse an EndpointId from its string representation.
    pub fn parse_node_id(s: &str) -> Result<EndpointId, String> {
        s.parse::<EndpointId>()
            .map_err(|e| format!("Invalid Iroh NodeId: {}", e))
    }

    /// Get or initialize the IrohClient (lazy, one-time setup).
    async fn get_client(&self) -> Result<&IrohClient, String> {
        self.client
            .get_or_try_init(|| async {
                IrohClient::new()
                    .await
                    .map_err(|e| format!("Failed to create Iroh client: {}", e))
            })
            .await
    }

    /// Send a JSON-newline RPC request and read the response.
    async fn rpc_call(&self, method: &str, params: Value) -> Result<Value, String> {
        let client = self.get_client().await?;
        let conn = client
            .connect(self.endpoint_id)
            .await
            .map_err(|e| format!("Iroh connection failed: {}", e))?;

        let (mut send, recv) = conn
            .open_bi()
            .await
            .map_err(|e| format!("Failed to open bidi stream: {}", e))?;

        // Build request JSON line
        let request = serde_json::json!({
            "method": method,
            "params": params,
        });
        let mut request_bytes = serde_json::to_vec(&request)
            .map_err(|e| format!("Failed to serialize request: {}", e))?;
        request_bytes.push(b'\n');

        send.write_all(&request_bytes)
            .await
            .map_err(|e| format!("Failed to write request: {}", e))?;
        send.finish()
            .map_err(|e| format!("Failed to finish send stream: {}", e))?;

        // Read response line
        let mut reader = BufReader::new(recv);
        let mut response_line = String::new();
        reader
            .read_line(&mut response_line)
            .await
            .map_err(|e| format!("Failed to read response: {}", e))?;

        if response_line.is_empty() {
            return Err("Empty response from mint".to_string());
        }

        let response: Value = serde_json::from_str(response_line.trim())
            .map_err(|e| format!("Failed to parse response JSON: {}", e))?;

        // NUT-00 compliant error format
        if let Some(detail) = response.get("detail") {
            let code = response.get("code").and_then(|c| c.as_u64()).unwrap_or(0);
            return Err(format!("Mint error ({}): {}", code, detail));
        }
        // Legacy error format fallback
        if let Some(err) = response.get("error") {
            return Err(format!("Mint RPC error: {}", err));
        }

        Ok(response)
    }
}

#[async_trait]
impl MintTransportClient for IrohMintTransport {
    async fn get_keysets_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>, String> {
        let resp = self.rpc_call("get_keysets_lifecycle", Value::Null).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        serde_json::from_value(result.clone())
            .map_err(|e| format!("Failed to deserialize keysets lifecycle: {}", e))
    }

    async fn get_tranches(&self) -> Result<TrancheConfigResponse, String> {
        let resp = self.rpc_call("get_tranches", Value::Null).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        serde_json::from_value(result.clone())
            .map_err(|e| format!("Failed to deserialize tranche config: {}", e))
    }

    async fn query_quotes_by_pubkey(
        &self,
        wallet: &Wallet,
        unit: Option<&str>,
        state: QuoteState,
    ) -> Result<Vec<Quote>, String> {
        let params = serde_json::json!({
            "pubkey": wallet.public_key_hex(),
            "unit": unit,
            "state": state.as_str(),
        });
        let resp = self.rpc_call("query_quotes_by_pubkey", params).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        serde_json::from_value(result.clone())
            .map_err(|e| format!("Failed to deserialize quotes: {}", e))
    }

    async fn create_melt_quote(
        &self,
        keyset_id: &str,
        amount: u64,
        invoice: &str,
    ) -> Result<MeltQuoteResponse, String> {
        let params = serde_json::json!({
            "keyset_id": keyset_id,
            "amount": amount,
            "request": invoice,
        });
        let resp = self.rpc_call("create_melt_quote", params).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        serde_json::from_value(result.clone())
            .map_err(|e| format!("Failed to deserialize melt quote: {}", e))
    }

    async fn execute_melt(
        &self,
        quote_id: &str,
        proofs: Vec<ProofForMelt>,
    ) -> Result<MeltExecuteResponse, String> {
        let params = serde_json::json!({
            "quote": quote_id,
            "inputs": proofs,
        });
        let resp = self.rpc_call("execute_melt", params).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        serde_json::from_value(result.clone())
            .map_err(|e| format!("Failed to deserialize melt response: {}", e))
    }

    async fn melt_preview(
        &self,
        keyset_id: &str,
        amount: u64,
    ) -> Result<MeltPreviewResponse, String> {
        let params = serde_json::json!({
            "keyset_id": keyset_id,
            "amount": amount,
        });
        let resp = self.rpc_call("melt_preview", params).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        serde_json::from_value(result.clone())
            .map_err(|e| format!("Failed to deserialize melt preview: {}", e))
    }

    async fn get_keysets(&self) -> Result<serde_json::Value, String> {
        let resp = self.rpc_call("get_keysets", Value::Null).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        Ok(result.clone())
    }

    async fn get_keyset_keys(&self, keyset_id: &str) -> Result<serde_json::Value, String> {
        let params = serde_json::json!({"keyset_id": keyset_id});
        let resp = self.rpc_call("get_keyset_keys", params).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        Ok(result.clone())
    }

    async fn mint_tokens(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        let resp = self.rpc_call("mint_tokens", request).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        Ok(result.clone())
    }

    async fn swap(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        let resp = self.rpc_call("swap", request).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        Ok(result.clone())
    }

    async fn get_mint_quote(&self, quote_id: &str) -> Result<serde_json::Value, String> {
        let params = serde_json::json!({"quote_id": quote_id});
        let resp = self.rpc_call("get_mint_quote", params).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        Ok(result.clone())
    }

    fn mint_node_id(&self) -> &str {
        &self.mint_node_id
    }
}
