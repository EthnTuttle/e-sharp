//! Trait abstraction over the mint transport layer.
//!
//! Allows the wallet task to communicate with the mint via HTTP (existing)
//! or Iroh (future P2P transport) without changing business logic.

use async_trait::async_trait;

use ehash_cli::client::Quote;
use ehash_cli::melt::{
    KeysetLifecycleInfo, MeltExecuteResponse, MeltPreviewResponse, MeltQuoteResponse,
    ProofForMelt, TrancheConfigResponse,
};
use ehash_cli::wallet::Wallet;
use ehash_cli::{MintClient, QuoteState};

/// Trait abstracting mint API transport (HTTP, Iroh, mock, etc.).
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

    /// Get the base URL or endpoint identifier for this transport.
    /// Used by operations that need to construct a MintRedeemer or similar.
    fn mint_url(&self) -> &str;
}

// ---------------------------------------------------------------------------
// HTTP implementation (wraps existing MintClient)
// ---------------------------------------------------------------------------

/// HTTP-based mint transport using the existing `MintClient` from ehash-cli.
pub struct HttpMintTransport {
    client: MintClient,
    url: String,
}

impl HttpMintTransport {
    /// Create a new HTTP transport pointing at the given mint URL.
    pub fn new(mint_url: &str) -> Self {
        Self {
            client: MintClient::new(mint_url),
            url: mint_url.to_string(),
        }
    }
}

#[async_trait]
impl MintTransportClient for HttpMintTransport {
    async fn get_keysets_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>, String> {
        self.client
            .get_keysets_lifecycle()
            .await
            .map_err(|e| e.to_string())
    }

    async fn get_tranches(&self) -> Result<TrancheConfigResponse, String> {
        self.client.get_tranches().await.map_err(|e| e.to_string())
    }

    async fn query_quotes_by_pubkey(
        &self,
        wallet: &Wallet,
        unit: Option<&str>,
        state: QuoteState,
    ) -> Result<Vec<Quote>, String> {
        self.client
            .query_quotes_by_pubkey(wallet, unit, state)
            .await
            .map_err(|e| e.to_string())
    }

    async fn create_melt_quote(
        &self,
        keyset_id: &str,
        amount: u64,
        invoice: &str,
    ) -> Result<MeltQuoteResponse, String> {
        self.client
            .create_melt_quote(keyset_id, amount, invoice)
            .await
            .map_err(|e| e.to_string())
    }

    async fn execute_melt(
        &self,
        quote_id: &str,
        proofs: Vec<ProofForMelt>,
    ) -> Result<MeltExecuteResponse, String> {
        self.client
            .execute_melt(quote_id, proofs)
            .await
            .map_err(|e| e.to_string())
    }

    async fn melt_preview(
        &self,
        keyset_id: &str,
        amount: u64,
    ) -> Result<MeltPreviewResponse, String> {
        self.client
            .melt_preview(keyset_id, amount)
            .await
            .map_err(|e| e.to_string())
    }

    fn mint_url(&self) -> &str {
        &self.url
    }
}

// ---------------------------------------------------------------------------
// Iroh (P2P) implementation — behind cfg(feature = "iroh-transport")
// ---------------------------------------------------------------------------

#[cfg(feature = "iroh-transport")]
mod iroh_impl {
    use super::*;
    use ehash_iroh::{EndpointId, IrohClient};
    use serde_json::Value;
    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::sync::OnceCell;

    /// Iroh-based P2P mint transport using JSON-newline over bidi streams.
    pub struct IrohMintTransport {
        endpoint_id: EndpointId,
        client: OnceCell<IrohClient>,
    }

    impl IrohMintTransport {
        /// Create a new Iroh transport targeting the given mint node.
        pub fn new(endpoint_id: EndpointId) -> Self {
            Self {
                endpoint_id,
                client: OnceCell::new(),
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

            // Check for error field in response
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

        fn mint_url(&self) -> &str {
            // Iroh transport does not have a traditional URL; return the endpoint ID string.
            // This is used by MintRedeemer which still requires HTTP, so callers must
            // handle this case (e.g., not attempt token minting via Iroh yet).
            ""
        }
    }
}

#[cfg(feature = "iroh-transport")]
pub use iroh_impl::IrohMintTransport;
