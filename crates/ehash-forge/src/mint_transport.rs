//! Trait abstraction over the mint transport layer.
//!
//! Two transports are available, selected via forge config `mint_transport`:
//! - `IrohMintTransport`: JSON-newline over Iroh QUIC (P2P, NAT traversal)
//! - `HttpMintTransport`: standard CDK HTTP API (reliable for LAN/co-located mints)

use std::time::Duration;

use async_trait::async_trait;

use ehash_cli::client::Quote;
use ehash_cli::melt::{
    KeysetLifecycleInfo, MeltExecuteResponse, MeltPreviewResponse, MeltQuoteResponse, ProofForMelt,
    TrancheConfigResponse,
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

    /// Create a melt quote for converting ehash tokens to Lightning. `unit`
    /// is the keyset's unit (the mint refuses any other quote unit).
    async fn create_melt_quote(
        &self,
        keyset_id: &str,
        unit: &str,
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

    /// Check proof states (NUT-07 request/response as JSON).
    async fn check_state(&self, request: serde_json::Value) -> Result<serde_json::Value, String>;

    /// Get a mint quote by ID.
    async fn get_mint_quote(&self, quote_id: &str) -> Result<serde_json::Value, String>;

    /// Ask for the signatures on previously signed outputs (NUT-09 restore
    /// request/response as JSON).
    async fn restore(&self, request: serde_json::Value) -> Result<serde_json::Value, String>;

    /// Get the mint node ID for building iroh:// provenance URLs.
    fn mint_node_id(&self) -> &str;
}

// ---------------------------------------------------------------------------
// Iroh (P2P) implementation — JSON-newline over QUIC bidi streams
// ---------------------------------------------------------------------------

use ehash_iroh::conn::EndpointAddr;
use ehash_iroh::{EndpointId, IrohClient};
use serde_json::Value;
use std::net::SocketAddr;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::OnceCell;

/// Iroh-based P2P mint transport using JSON-newline over bidi streams.
pub struct IrohMintTransport {
    endpoint_id: EndpointId,
    /// Optional direct socket address hint (bypasses relay/mDNS discovery).
    direct_addr: Option<SocketAddr>,
    client: OnceCell<IrohClient>,
    /// The mint node ID string (exposed for building iroh:// URLs).
    pub mint_node_id: String,
}

impl IrohMintTransport {
    /// Create a new Iroh transport targeting the given mint node.
    pub fn new(endpoint_id: EndpointId, mint_node_id: String) -> Self {
        Self {
            endpoint_id,
            direct_addr: None,
            client: OnceCell::new(),
            mint_node_id,
        }
    }

    /// Set a direct address hint for connecting without relay/discovery.
    pub fn with_direct_addr(mut self, addr: SocketAddr) -> Self {
        self.direct_addr = Some(addr);
        self
    }

    /// Parse an EndpointId from its string representation.
    pub fn parse_node_id(s: &str) -> Result<EndpointId, String> {
        s.parse::<EndpointId>()
            .map_err(|e| format!("Invalid Iroh NodeId: {}", e))
    }

    /// Get or initialize the IrohClient (lazy, one-time setup).
    /// Uses direct mode (no relay) when a direct address is configured.
    async fn get_client(&self) -> Result<&IrohClient, String> {
        let has_direct = self.direct_addr.is_some();
        self.client
            .get_or_try_init(|| async {
                if has_direct {
                    IrohClient::new_direct()
                        .await
                        .map_err(|e| format!("Failed to create direct Iroh client: {}", e))
                } else {
                    IrohClient::new()
                        .await
                        .map_err(|e| format!("Failed to create Iroh client: {}", e))
                }
            })
            .await
    }

    /// Send a JSON-newline RPC request and read the response.
    async fn rpc_call(&self, method: &str, params: Value) -> Result<Value, String> {
        let client = self.get_client().await?;

        let addr = match self.direct_addr {
            Some(socket_addr) => EndpointAddr::new(self.endpoint_id).with_ip_addr(socket_addr),
            None => EndpointAddr::new(self.endpoint_id),
        };

        let conn = client
            .connect_addr(addr)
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
        unit: &str,
        amount: u64,
        invoice: &str,
    ) -> Result<MeltQuoteResponse, String> {
        let params = serde_json::json!({
            "keyset_id": keyset_id,
            "unit": unit,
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

    async fn check_state(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        let resp = self.rpc_call("check_state", request).await?;
        let result = resp
            .get("result")
            .ok_or_else(|| "Missing 'result' in response".to_string())?;
        Ok(result.clone())
    }

    async fn restore(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        let resp = self.rpc_call("restore", request).await?;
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

// ---------------------------------------------------------------------------
// HTTP transport: standard CDK Cashu mint HTTP API
// ---------------------------------------------------------------------------

/// HTTP-based mint transport targeting a CDK mint's REST API.
///
/// Reliable for LAN or co-located mints where Iroh QUIC discovery/handshake
/// is unavailable (e.g., behind a VPN, or iroh bug #4325).
pub struct HttpMintTransport {
    client: reqwest::Client,
    base_url: String,
    /// The mint node ID string (for building iroh:// provenance URLs).
    pub mint_node_id: String,
}

impl HttpMintTransport {
    /// Create a new HTTP transport targeting the given mint base URL.
    pub fn new(base_url: String, mint_node_id: String) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("Failed to build reqwest client");
        Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            mint_node_id,
        }
    }

    /// Helper: GET request returning JSON.
    async fn get_json(&self, path: &str) -> Result<Value, String> {
        let url = format!("{}{}", self.base_url, path);
        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("HTTP GET {} failed: {}", path, e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("HTTP {} returned {}: {}", path, status, body));
        }

        resp.json::<Value>()
            .await
            .map_err(|e| format!("Failed to parse JSON from {}: {}", path, e))
    }

    /// Helper: POST request with JSON body returning JSON.
    async fn post_json(&self, path: &str, body: &Value) -> Result<Value, String> {
        let url = format!("{}{}", self.base_url, path);
        let resp = self
            .client
            .post(&url)
            .json(body)
            .send()
            .await
            .map_err(|e| format!("HTTP POST {} failed: {}", path, e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body_text = resp.text().await.unwrap_or_default();
            // Try to parse NUT-00 error format
            if let Ok(err_json) = serde_json::from_str::<Value>(&body_text) {
                if let Some(detail) = err_json.get("detail") {
                    let code = err_json.get("code").and_then(|c| c.as_u64()).unwrap_or(0);
                    return Err(format!("Mint error ({}): {}", code, detail));
                }
            }
            return Err(format!("HTTP {} returned {}: {}", path, status, body_text));
        }

        resp.json::<Value>()
            .await
            .map_err(|e| format!("Failed to parse JSON from {}: {}", path, e))
    }
}

#[async_trait]
impl MintTransportClient for HttpMintTransport {
    async fn get_keysets_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>, String> {
        let resp = self.get_json("/v1/keysets/lifecycle").await?;
        let keysets = resp
            .get("keysets")
            .ok_or_else(|| "Missing 'keysets' in lifecycle response".to_string())?;
        serde_json::from_value(keysets.clone())
            .map_err(|e| format!("Failed to deserialize keysets lifecycle: {}", e))
    }

    async fn get_tranches(&self) -> Result<TrancheConfigResponse, String> {
        let resp = self.get_json("/v1/tranches").await?;
        serde_json::from_value(resp)
            .map_err(|e| format!("Failed to deserialize tranche config: {}", e))
    }

    async fn query_quotes_by_pubkey(
        &self,
        wallet: &Wallet,
        unit: Option<&str>,
        state: QuoteState,
    ) -> Result<Vec<Quote>, String> {
        use std::time::{SystemTime, UNIX_EPOCH};

        let pubkey_hex = wallet.public_key_hex();
        let pubkey_bytes = wallet.public_key_bytes();
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| format!("System time error: {}", e))?
            .as_secs();

        // Build signature message: SHA256("quote_lookup" || pubkey || timestamp || unit || state)
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(b"quote_lookup");
        hasher.update(&pubkey_bytes);
        hasher.update(timestamp.to_string().as_bytes());
        hasher.update(unit.unwrap_or(""));
        hasher.update(state.as_str().unwrap_or(""));
        let message: [u8; 32] = hasher.finalize().into();

        let signature = wallet.sign_schnorr(&message);

        let body = serde_json::json!({
            "pubkey": pubkey_hex,
            "timestamp": timestamp,
            "signature": signature,
            "unit": unit,
            "state": state.as_str(),
        });

        let resp = self.post_json("/v1/mint/quote/ehash/pubkey", &body).await?;

        let quotes = resp
            .get("quotes")
            .ok_or_else(|| "Missing 'quotes' in response".to_string())?;
        serde_json::from_value(quotes.clone())
            .map_err(|e| format!("Failed to deserialize quotes: {}", e))
    }

    async fn create_melt_quote(
        &self,
        keyset_id: &str,
        unit: &str,
        amount: u64,
        invoice: &str,
    ) -> Result<MeltQuoteResponse, String> {
        let request_json = serde_json::json!({
            "keyset_id": keyset_id,
            "ehash_amount": amount,
            "bolt11": invoice
        })
        .to_string();

        let body = serde_json::json!({
            "method": "ehash",
            "request": request_json,
            "unit": unit,
        });

        let resp = self.post_json("/v1/melt/quote/ehash", &body).await?;
        serde_json::from_value(resp).map_err(|e| format!("Failed to deserialize melt quote: {}", e))
    }

    async fn execute_melt(
        &self,
        quote_id: &str,
        proofs: Vec<ProofForMelt>,
    ) -> Result<MeltExecuteResponse, String> {
        let body = serde_json::json!({
            "quote": quote_id,
            "inputs": proofs,
        });

        let resp = self.post_json("/v1/melt/ehash", &body).await?;
        serde_json::from_value(resp)
            .map_err(|e| format!("Failed to deserialize melt response: {}", e))
    }

    async fn melt_preview(
        &self,
        keyset_id: &str,
        amount: u64,
    ) -> Result<MeltPreviewResponse, String> {
        let body = serde_json::json!({
            "keyset_id": keyset_id,
            "ehash_amount": amount,
        });

        let resp = self.post_json("/v1/keysets/melt/preview", &body).await?;
        serde_json::from_value(resp)
            .map_err(|e| format!("Failed to deserialize melt preview: {}", e))
    }

    async fn get_keysets(&self) -> Result<serde_json::Value, String> {
        self.get_json("/v1/keysets").await
    }

    async fn get_keyset_keys(&self, keyset_id: &str) -> Result<serde_json::Value, String> {
        self.get_json(&format!("/v1/keys/{}", keyset_id)).await
    }

    async fn mint_tokens(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        self.post_json("/v1/mint/ehash", &request).await
    }

    async fn swap(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        self.post_json("/v1/swap", &request).await
    }

    async fn check_state(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        self.post_json("/v1/checkstate", &request).await
    }

    async fn restore(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        self.post_json("/v1/restore", &request).await
    }

    async fn get_mint_quote(&self, quote_id: &str) -> Result<serde_json::Value, String> {
        self.get_json(&format!("/v1/mint/quote/ehash/{}", quote_id))
            .await
    }

    fn mint_node_id(&self) -> &str {
        &self.mint_node_id
    }
}
