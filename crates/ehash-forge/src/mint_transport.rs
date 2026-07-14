//! Trait abstraction over the mint transport layer.
//!
//! Two implementations are provided:
//! - `IrohMintTransport`: P2P via Iroh (JSON-newline over QUIC bidi streams)
//! - `HttpMintTransport`: localhost HTTP fallback for same-machine mint
//!
//! `FallbackTransport` tries Iroh first, falling back to HTTP on failure.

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

// ---------------------------------------------------------------------------
// HTTP (localhost) implementation — fallback for same-machine mint
// ---------------------------------------------------------------------------

use std::time::Duration;

/// HTTP-based mint transport targeting a localhost CDK mint.
///
/// Used as a fallback when Iroh P2P connections fail (e.g., two Iroh
/// endpoints on the same machine hitting iroh bug #4325).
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
        // GET /v1/keysets/lifecycle -> {"keysets": [...]}
        let resp = self.get_json("/v1/keysets/lifecycle").await?;
        let keysets = resp
            .get("keysets")
            .ok_or_else(|| "Missing 'keysets' in lifecycle response".to_string())?;
        serde_json::from_value(keysets.clone())
            .map_err(|e| format!("Failed to deserialize keysets lifecycle: {}", e))
    }

    async fn get_tranches(&self) -> Result<TrancheConfigResponse, String> {
        // GET /v1/tranches -> TrancheConfigResponse directly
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
        // POST /v1/mint/quote/ehash/pubkey with NUT-28 auth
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

        // Response: {"quotes": [...]}
        let quotes = resp
            .get("quotes")
            .ok_or_else(|| "Missing 'quotes' in response".to_string())?;
        serde_json::from_value(quotes.clone())
            .map_err(|e| format!("Failed to deserialize quotes: {}", e))
    }

    async fn create_melt_quote(
        &self,
        keyset_id: &str,
        amount: u64,
        invoice: &str,
    ) -> Result<MeltQuoteResponse, String> {
        // POST /v1/melt/quote/ehash
        let request_json = serde_json::json!({
            "keyset_id": keyset_id,
            "ehash_amount": amount,
            "bolt11": invoice
        })
        .to_string();

        let body = serde_json::json!({
            "method": "ehash",
            "request": request_json,
            "unit": "ehash",
        });

        let resp = self.post_json("/v1/melt/quote/ehash", &body).await?;
        serde_json::from_value(resp)
            .map_err(|e| format!("Failed to deserialize melt quote: {}", e))
    }

    async fn execute_melt(
        &self,
        quote_id: &str,
        proofs: Vec<ProofForMelt>,
    ) -> Result<MeltExecuteResponse, String> {
        // POST /v1/melt/ehash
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
        // POST /v1/keysets/melt/preview
        let body = serde_json::json!({
            "keyset_id": keyset_id,
            "ehash_amount": amount,
        });

        let resp = self.post_json("/v1/keysets/melt/preview", &body).await?;
        serde_json::from_value(resp)
            .map_err(|e| format!("Failed to deserialize melt preview: {}", e))
    }

    async fn get_keysets(&self) -> Result<serde_json::Value, String> {
        // GET /v1/keysets -> CDK KeysetResponse directly
        self.get_json("/v1/keysets").await
    }

    async fn get_keyset_keys(&self, keyset_id: &str) -> Result<serde_json::Value, String> {
        // GET /v1/keys/{keyset_id} -> CDK KeysResponse directly
        self.get_json(&format!("/v1/keys/{}", keyset_id)).await
    }

    async fn mint_tokens(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        // POST /v1/mint/ehash -> CDK MintResponse directly
        self.post_json("/v1/mint/ehash", &request).await
    }

    async fn swap(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        // POST /v1/swap -> CDK SwapResponse directly
        self.post_json("/v1/swap", &request).await
    }

    async fn get_mint_quote(&self, quote_id: &str) -> Result<serde_json::Value, String> {
        // GET /v1/mint/quote/ehash/{quote_id}
        self.get_json(&format!("/v1/mint/quote/ehash/{}", quote_id))
            .await
    }

    fn mint_node_id(&self) -> &str {
        &self.mint_node_id
    }
}

// ---------------------------------------------------------------------------
// Fallback transport: Iroh first, HTTP on failure
// ---------------------------------------------------------------------------

use tracing::warn as tracing_warn;

/// Transport that tries Iroh first and falls back to HTTP on failure.
///
/// Designed for same-machine setups where two Iroh endpoints may fail to
/// connect due to iroh bug #4325 (internal queue saturation).
pub struct FallbackTransport {
    iroh: IrohMintTransport,
    http: HttpMintTransport,
}

impl FallbackTransport {
    pub fn new(iroh: IrohMintTransport, http: HttpMintTransport) -> Self {
        Self { iroh, http }
    }
}

/// Macro to implement fallback logic for each trait method.
/// Tries Iroh with a 5-second timeout, falls back to HTTP on any failure.
macro_rules! fallback_method {
    ($self:ident, $method:ident $(, $arg:expr)*) => {{
        let iroh_result = tokio::time::timeout(
            Duration::from_secs(5),
            $self.iroh.$method($($arg),*),
        ).await;

        match iroh_result {
            Ok(Ok(val)) => Ok(val),
            Ok(Err(e)) => {
                tracing_warn!("Iroh transport failed for {}, falling back to HTTP: {}", stringify!($method), e);
                $self.http.$method($($arg),*).await
            }
            Err(_) => {
                tracing_warn!("Iroh transport timed out for {}, falling back to HTTP", stringify!($method));
                $self.http.$method($($arg),*).await
            }
        }
    }};
}

#[async_trait]
impl MintTransportClient for FallbackTransport {
    async fn get_keysets_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>, String> {
        fallback_method!(self, get_keysets_lifecycle)
    }

    async fn get_tranches(&self) -> Result<TrancheConfigResponse, String> {
        fallback_method!(self, get_tranches)
    }

    async fn query_quotes_by_pubkey(
        &self,
        wallet: &Wallet,
        unit: Option<&str>,
        state: QuoteState,
    ) -> Result<Vec<Quote>, String> {
        fallback_method!(self, query_quotes_by_pubkey, wallet, unit, state)
    }

    async fn create_melt_quote(
        &self,
        keyset_id: &str,
        amount: u64,
        invoice: &str,
    ) -> Result<MeltQuoteResponse, String> {
        fallback_method!(self, create_melt_quote, keyset_id, amount, invoice)
    }

    async fn execute_melt(
        &self,
        quote_id: &str,
        proofs: Vec<ProofForMelt>,
    ) -> Result<MeltExecuteResponse, String> {
        // Can't use the macro here since proofs is Vec (not Copy)
        let iroh_proofs = proofs.clone();
        let iroh_result = tokio::time::timeout(
            Duration::from_secs(5),
            self.iroh.execute_melt(quote_id, iroh_proofs),
        )
        .await;

        match iroh_result {
            Ok(Ok(val)) => Ok(val),
            Ok(Err(e)) => {
                tracing_warn!("Iroh transport failed for execute_melt, falling back to HTTP: {}", e);
                self.http.execute_melt(quote_id, proofs).await
            }
            Err(_) => {
                tracing_warn!("Iroh transport timed out for execute_melt, falling back to HTTP");
                self.http.execute_melt(quote_id, proofs).await
            }
        }
    }

    async fn melt_preview(
        &self,
        keyset_id: &str,
        amount: u64,
    ) -> Result<MeltPreviewResponse, String> {
        fallback_method!(self, melt_preview, keyset_id, amount)
    }

    async fn get_keysets(&self) -> Result<serde_json::Value, String> {
        fallback_method!(self, get_keysets)
    }

    async fn get_keyset_keys(&self, keyset_id: &str) -> Result<serde_json::Value, String> {
        fallback_method!(self, get_keyset_keys, keyset_id)
    }

    async fn mint_tokens(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        // Can't use the macro since Value is not Copy -- clone it
        let iroh_request = request.clone();
        let iroh_result = tokio::time::timeout(
            Duration::from_secs(5),
            self.iroh.mint_tokens(iroh_request),
        )
        .await;

        match iroh_result {
            Ok(Ok(val)) => Ok(val),
            Ok(Err(e)) => {
                tracing_warn!("Iroh transport failed for mint_tokens, falling back to HTTP: {}", e);
                self.http.mint_tokens(request).await
            }
            Err(_) => {
                tracing_warn!("Iroh transport timed out for mint_tokens, falling back to HTTP");
                self.http.mint_tokens(request).await
            }
        }
    }

    async fn swap(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
        // Can't use the macro since Value is not Copy -- clone it
        let iroh_request = request.clone();
        let iroh_result = tokio::time::timeout(
            Duration::from_secs(5),
            self.iroh.swap(iroh_request),
        )
        .await;

        match iroh_result {
            Ok(Ok(val)) => Ok(val),
            Ok(Err(e)) => {
                tracing_warn!("Iroh transport failed for swap, falling back to HTTP: {}", e);
                self.http.swap(request).await
            }
            Err(_) => {
                tracing_warn!("Iroh transport timed out for swap, falling back to HTTP");
                self.http.swap(request).await
            }
        }
    }

    async fn get_mint_quote(&self, quote_id: &str) -> Result<serde_json::Value, String> {
        fallback_method!(self, get_mint_quote, quote_id)
    }

    fn mint_node_id(&self) -> &str {
        self.iroh.mint_node_id()
    }
}
