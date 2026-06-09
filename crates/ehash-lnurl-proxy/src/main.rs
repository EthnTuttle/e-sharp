//! ehash-lnurl-proxy: Lightweight LNURL HTTP server that proxies invoice
//! generation requests to the ehash-mint via Iroh (QUIC P2P through NAT).
//!
//! Implements LUD-06 (payRequest), LUD-09 (successAction), LUD-11 (verify),
//! and LUD-16 (Lightning Address / well-known).
//!
//! Lightning Address: mint@ln.virginiafreedom.tech

use std::sync::Arc;

use anyhow::{Context, Result};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, BufReader};
use tracing::{error, info, warn};

use ehash_iroh::{EndpointId, IrohClient};

// ─── Config ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
struct Config {
    /// The mint's Iroh EndpointId (hex-encoded public key).
    mint_endpoint_id: String,
    /// Domain name (e.g. "ln.virginiafreedom.tech").
    domain: String,
    /// Username part of the Lightning Address (e.g. "mint").
    name: String,
    /// Listen address for the HTTP server (e.g. "0.0.0.0:3080").
    listen_addr: String,
    /// Minimum sendable amount in millisatoshis.
    min_sendable_msat: u64,
    /// Maximum sendable amount in millisatoshis.
    max_sendable_msat: u64,
    /// Maximum comment length (0 = disabled).
    comment_allowed: u16,
}

// ─── App State ──────────────────────────────────────────────────────────────

#[derive(Clone)]
struct AppState {
    config: Arc<Config>,
    iroh_client: Arc<IrohClient>,
    mint_endpoint_id: EndpointId,
}

// ─── LNURL JSON types ───────────────────────────────────────────────────────

/// LUD-06 first-call response (payRequest tag).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LnurlPayResponse {
    callback: String,
    max_sendable: u64,
    min_sendable: u64,
    metadata: String,
    tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    comment_allowed: Option<u16>,
}

/// LUD-06 callback response containing the BOLT11 invoice.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LnurlCallbackResponse {
    pr: String,
    routes: Vec<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    success_action: Option<SuccessAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    verify: Option<String>,
}

/// LUD-09 success action (message type).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SuccessAction {
    tag: String,
    message: String,
}

/// LUD-11 verify response.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct VerifyResponse {
    settled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    preimage: Option<String>,
}

/// LNURL error response.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct LnurlErrorResponse {
    status: String,
    reason: String,
}

impl LnurlErrorResponse {
    fn new(reason: impl Into<String>) -> Self {
        Self {
            status: "ERROR".to_string(),
            reason: reason.into(),
        }
    }
}

/// Health check response.
#[derive(Debug, Serialize)]
struct HealthResponse {
    status: String,
    mint_reachable: bool,
}

// ─── RPC protocol types (JSON-over-QUIC-stream) ─────────────────────────────

/// Request sent to the mint over the Iroh QUIC stream.
#[derive(Debug, Serialize)]
struct RpcRequest {
    method: String,
    params: serde_json::Value,
}

/// Response received from the mint over the Iroh QUIC stream.
#[derive(Debug, Deserialize)]
struct RpcResponse {
    #[serde(default)]
    error: Option<String>,
    #[serde(flatten)]
    data: serde_json::Value,
}

// ─── Main ───────────────────────────────────────────────────────────────────

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let config_path = std::env::args()
        .nth(1)
        .or_else(|| {
            // Support --config <path> style
            let args: Vec<String> = std::env::args().collect();
            args.iter()
                .position(|a| a == "--config")
                .and_then(|i| args.get(i + 1).cloned())
        })
        .unwrap_or_else(|| "ehash-lnurl-proxy.toml".to_string());

    let config_str = std::fs::read_to_string(&config_path)
        .with_context(|| format!("reading config file: {}", config_path))?;
    let config: Config =
        toml::from_str(&config_str).with_context(|| "parsing config file")?;

    info!(
        domain = %config.domain,
        name = %config.name,
        listen_addr = %config.listen_addr,
        "Starting ehash-lnurl-proxy"
    );

    // Parse the mint's EndpointId
    let mint_endpoint_id: EndpointId = config
        .mint_endpoint_id
        .parse()
        .with_context(|| "parsing mint_endpoint_id")?;

    // Create the Iroh client
    let iroh_client = IrohClient::new()
        .await
        .context("creating Iroh client")?;

    info!(client_id = %iroh_client.id(), "Iroh client ready");

    let state = AppState {
        config: Arc::new(config.clone()),
        iroh_client: Arc::new(iroh_client),
        mint_endpoint_id,
    };

    let app = build_router(state);

    let listener = tokio::net::TcpListener::bind(&config.listen_addr)
        .await
        .with_context(|| format!("binding to {}", config.listen_addr))?;

    info!(addr = %config.listen_addr, "HTTP server listening");
    axum::serve(listener, app).await.context("serving HTTP")?;

    Ok(())
}

// ─── Handlers ───────────────────────────────────────────────────────────────

/// GET /.well-known/lnurlp/{name}
///
/// LUD-16 Lightning Address discovery endpoint.
async fn get_lnurl_pay(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<Json<LnurlPayResponse>, (StatusCode, Json<LnurlErrorResponse>)> {
    if name != state.config.name {
        return Err((
            StatusCode::NOT_FOUND,
            Json(LnurlErrorResponse::new(format!("User '{}' not found", name))),
        ));
    }

    let metadata = build_metadata(&state.config.name, &state.config.domain);
    let callback = format!(
        "https://{}/lnurlp/callback/{}",
        state.config.domain, state.config.name
    );

    Ok(Json(LnurlPayResponse {
        callback,
        max_sendable: state.config.max_sendable_msat,
        min_sendable: state.config.min_sendable_msat,
        metadata,
        tag: "payRequest".to_string(),
        comment_allowed: if state.config.comment_allowed > 0 {
            Some(state.config.comment_allowed)
        } else {
            None
        },
    }))
}

/// Query parameters for the callback endpoint.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct CallbackParams {
    /// Amount in millisatoshis.
    amount: u64,
    /// Optional payer comment.
    comment: Option<String>,
}

/// GET /lnurlp/callback/{name}?amount=<msat>&comment=<optional>
///
/// LUD-06 callback: proxies invoice generation to the mint via Iroh.
async fn get_callback(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Query(params): Query<CallbackParams>,
) -> Result<Json<LnurlCallbackResponse>, (StatusCode, Json<LnurlErrorResponse>)> {
    if name != state.config.name {
        return Err((
            StatusCode::NOT_FOUND,
            Json(LnurlErrorResponse::new(format!("User '{}' not found", name))),
        ));
    }

    let amount_msat = params.amount;

    // Validate amount range
    if amount_msat < state.config.min_sendable_msat {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(LnurlErrorResponse::new(format!(
                "Amount {}msat is below minimum {}msat",
                amount_msat, state.config.min_sendable_msat
            ))),
        ));
    }
    if amount_msat > state.config.max_sendable_msat {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(LnurlErrorResponse::new(format!(
                "Amount {}msat exceeds maximum {}msat",
                amount_msat, state.config.max_sendable_msat
            ))),
        ));
    }

    // Build metadata and compute its SHA256 hash
    let metadata = build_metadata(&state.config.name, &state.config.domain);
    let metadata_hash = Sha256::digest(metadata.as_bytes());
    let metadata_hash_hex = hex::encode(metadata_hash);

    // Connect to mint via Iroh and request invoice generation
    let conn = state
        .iroh_client
        .connect(state.mint_endpoint_id)
        .await
        .map_err(|e| {
            error!(error = %e, "Failed to connect to mint via Iroh");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(LnurlErrorResponse::new("Mint is unreachable")),
            )
        })?;

    // Open a bidirectional QUIC stream
    let (mut send, recv) = conn.open_bi().await.map_err(|e| {
        error!(error = %e, "Failed to open bi stream to mint");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(LnurlErrorResponse::new("Failed to open stream to mint")),
        )
    })?;

    // Send JSON request over the stream (newline-delimited)
    let rpc_req = RpcRequest {
        method: "generate_bolt11".to_string(),
        params: serde_json::json!({
            "amount_msat": amount_msat,
            "metadata_hash_hex": metadata_hash_hex,
            "expiry_secs": 600,
            "description": metadata
        }),
    };

    let mut req_bytes = serde_json::to_vec(&rpc_req).map_err(|e| {
        error!(error = %e, "Failed to serialize RPC request");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(LnurlErrorResponse::new("Internal error")),
        )
    })?;
    req_bytes.push(b'\n');

    send.write_all(&req_bytes).await.map_err(|e| {
        error!(error = %e, "Failed to write to mint stream");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(LnurlErrorResponse::new("Failed to communicate with mint")),
        )
    })?;
    send.finish().map_err(|e| {
        error!(error = %e, "Failed to finish send stream");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(LnurlErrorResponse::new("Failed to communicate with mint")),
        )
    })?;

    // Read JSON response (newline-delimited)
    let mut reader = BufReader::new(recv);
    let mut response_line = String::new();
    reader.read_line(&mut response_line).await.map_err(|e| {
        error!(error = %e, "Failed to read response from mint");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(LnurlErrorResponse::new("No response from mint")),
        )
    })?;

    let rpc_resp: RpcResponse = serde_json::from_str(&response_line).map_err(|e| {
        error!(error = %e, response = %response_line, "Failed to parse mint response");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(LnurlErrorResponse::new("Invalid response from mint")),
        )
    })?;

    if let Some(err) = rpc_resp.error {
        warn!(error = %err, "Mint returned error");
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(LnurlErrorResponse::new(format!("Mint error: {}", err))),
        ));
    }

    // Extract bolt11 and payment_hash from the response
    let bolt11 = rpc_resp.data["bolt11"].as_str().ok_or_else(|| {
        error!("Mint response missing bolt11 field");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(LnurlErrorResponse::new("Invalid mint response: missing bolt11")),
        )
    })?;

    let payment_hash = rpc_resp.data["payment_hash"].as_str().ok_or_else(|| {
        error!("Mint response missing payment_hash field");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(LnurlErrorResponse::new(
                "Invalid mint response: missing payment_hash",
            )),
        )
    })?;

    info!(
        payment_hash = %payment_hash,
        amount_msat = amount_msat,
        "LNURL-pay invoice proxied from mint"
    );

    let verify_url = format!(
        "https://{}/lnurlp/verify/{}/{}",
        state.config.domain, state.config.name, payment_hash
    );

    Ok(Json(LnurlCallbackResponse {
        pr: bolt11.to_string(),
        routes: vec![],
        success_action: Some(SuccessAction {
            tag: "message".to_string(),
            message: "Payment received - thank you for funding ehash miner payouts!".to_string(),
        }),
        verify: Some(verify_url),
    }))
}

/// GET /lnurlp/verify/{name}/{payment_hash}
///
/// LUD-11 payment verification: proxies check to mint via Iroh.
async fn get_verify(
    State(state): State<AppState>,
    Path((name, payment_hash)): Path<(String, String)>,
) -> Result<Json<VerifyResponse>, (StatusCode, Json<LnurlErrorResponse>)> {
    if name != state.config.name {
        return Err((
            StatusCode::NOT_FOUND,
            Json(LnurlErrorResponse::new(format!("User '{}' not found", name))),
        ));
    }

    // Validate payment hash format
    let hash_bytes = hex::decode(&payment_hash).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(LnurlErrorResponse::new("Invalid payment hash hex")),
        )
    })?;
    if hash_bytes.len() != 32 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(LnurlErrorResponse::new("Payment hash must be 32 bytes")),
        ));
    }

    // Connect to mint via Iroh
    let conn = state
        .iroh_client
        .connect(state.mint_endpoint_id)
        .await
        .map_err(|e| {
            error!(error = %e, "Failed to connect to mint via Iroh");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(LnurlErrorResponse::new("Mint is unreachable")),
            )
        })?;

    let (mut send, recv) = conn.open_bi().await.map_err(|e| {
        error!(error = %e, "Failed to open bi stream to mint");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(LnurlErrorResponse::new("Failed to open stream to mint")),
        )
    })?;

    // Send check_payment request
    let rpc_req = RpcRequest {
        method: "check_payment".to_string(),
        params: serde_json::json!({
            "payment_hash": payment_hash
        }),
    };

    let mut req_bytes = serde_json::to_vec(&rpc_req).map_err(|e| {
        error!(error = %e, "Failed to serialize RPC request");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(LnurlErrorResponse::new("Internal error")),
        )
    })?;
    req_bytes.push(b'\n');

    send.write_all(&req_bytes).await.map_err(|e| {
        error!(error = %e, "Failed to write to mint stream");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(LnurlErrorResponse::new("Failed to communicate with mint")),
        )
    })?;
    send.finish().map_err(|e| {
        error!(error = %e, "Failed to finish send stream");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(LnurlErrorResponse::new("Failed to communicate with mint")),
        )
    })?;

    // Read response
    let mut reader = BufReader::new(recv);
    let mut response_line = String::new();
    reader.read_line(&mut response_line).await.map_err(|e| {
        error!(error = %e, "Failed to read response from mint");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(LnurlErrorResponse::new("No response from mint")),
        )
    })?;

    let rpc_resp: RpcResponse = serde_json::from_str(&response_line).map_err(|e| {
        error!(error = %e, response = %response_line, "Failed to parse mint response");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(LnurlErrorResponse::new("Invalid response from mint")),
        )
    })?;

    if let Some(err) = rpc_resp.error {
        warn!(error = %err, "Mint returned error for check_payment");
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(LnurlErrorResponse::new(format!("Mint error: {}", err))),
        ));
    }

    let settled = rpc_resp.data["settled"].as_bool().unwrap_or(false);
    let preimage = rpc_resp.data["preimage"].as_str().map(|s| s.to_string());

    Ok(Json(VerifyResponse { settled, preimage }))
}

/// GET /health
///
/// Health check: verifies Iroh connectivity to the mint.
async fn get_health(State(state): State<AppState>) -> Json<HealthResponse> {
    let mint_reachable = state
        .iroh_client
        .connect(state.mint_endpoint_id)
        .await
        .is_ok();

    Json(HealthResponse {
        status: "ok".to_string(),
        mint_reachable,
    })
}

// ─── Helpers ────────────────────────────────────────────────────────────────

/// Build the LUD-06 metadata JSON string.
///
/// This is a JSON array of [mime-type, content] pairs used both for display
/// and for computing the invoice description_hash.
fn build_metadata(name: &str, domain: &str) -> String {
    serde_json::json!([
        ["text/identifier", format!("{}@{}", name, domain)],
        ["text/plain", "ehash mint - fund miner payouts"]
    ])
    .to_string()
}

/// Build the router (extracted for testability).
fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/.well-known/lnurlp/{name}", get(get_lnurl_pay))
        .route("/lnurlp/callback/{name}", get(get_callback))
        .route("/lnurlp/verify/{name}/{payment_hash}", get(get_verify))
        .route("/health", get(get_health))
        .with_state(state)
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn test_config() -> Config {
        Config {
            mint_endpoint_id: "a".repeat(64),
            domain: "test.example.com".to_string(),
            name: "testmint".to_string(),
            listen_addr: "127.0.0.1:0".to_string(),
            min_sendable_msat: 1_000,
            max_sendable_msat: 1_000_000_000,
            comment_allowed: 140,
        }
    }

    async fn test_state() -> AppState {
        let config = test_config();
        let iroh_client = IrohClient::new().await.expect("IrohClient::new in test");
        // Use the client's own ID as mint_endpoint_id — connections will fail
        // but validation-path tests return before reaching the connect call.
        let mint_endpoint_id = iroh_client.id();
        AppState {
            config: Arc::new(config),
            iroh_client: Arc::new(iroh_client),
            mint_endpoint_id,
        }
    }

    async fn response_body_json(response: axum::http::Response<Body>) -> serde_json::Value {
        let body = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&body).unwrap()
    }

    // ─── build_metadata tests ──────────────────────────────────────────────

    #[test]
    fn test_build_metadata_format() {
        let metadata = build_metadata("alice", "example.com");
        let parsed: serde_json::Value = serde_json::from_str(&metadata).unwrap();

        // Must be a JSON array with two entries
        let arr = parsed.as_array().unwrap();
        assert_eq!(arr.len(), 2);

        // First entry: text/identifier
        assert_eq!(arr[0][0], "text/identifier");
        assert_eq!(arr[0][1], "alice@example.com");

        // Second entry: text/plain
        assert_eq!(arr[1][0], "text/plain");
        assert_eq!(arr[1][1], "ehash mint - fund miner payouts");
    }

    #[test]
    fn test_build_metadata_deterministic() {
        let m1 = build_metadata("mint", "ln.example.com");
        let m2 = build_metadata("mint", "ln.example.com");
        assert_eq!(m1, m2);
    }

    #[test]
    fn test_build_metadata_sha256_consistency() {
        let metadata = build_metadata("mint", "ln.example.com");
        let hash1 = Sha256::digest(metadata.as_bytes());
        let hash2 = Sha256::digest(metadata.as_bytes());
        assert_eq!(hash1, hash2);
        // SHA256 output is always 32 bytes
        assert_eq!(hash1.len(), 32);
    }

    // ─── Config deserialization tests ──────────────────────────────────────

    #[test]
    fn test_config_deserialize_full() {
        let toml_str = r#"
            mint_endpoint_id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
            domain = "ln.test.com"
            name = "mymint"
            listen_addr = "0.0.0.0:3080"
            min_sendable_msat = 1000
            max_sendable_msat = 500000000
            comment_allowed = 255
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.domain, "ln.test.com");
        assert_eq!(config.name, "mymint");
        assert_eq!(config.listen_addr, "0.0.0.0:3080");
        assert_eq!(config.min_sendable_msat, 1000);
        assert_eq!(config.max_sendable_msat, 500_000_000);
        assert_eq!(config.comment_allowed, 255);
        assert_eq!(config.mint_endpoint_id.len(), 64);
    }

    #[test]
    fn test_config_deserialize_missing_field() {
        let toml_str = r#"
            domain = "ln.test.com"
            name = "mymint"
        "#;
        let result = toml::from_str::<Config>(toml_str);
        assert!(result.is_err());
    }

    // ─── LnurlErrorResponse tests ─────────────────────────────────────────

    #[test]
    fn test_error_response_format() {
        let err = LnurlErrorResponse::new("something went wrong");
        assert_eq!(err.status, "ERROR");
        assert_eq!(err.reason, "something went wrong");

        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json["status"], "ERROR");
        assert_eq!(json["reason"], "something went wrong");
    }

    #[test]
    fn test_error_response_from_format_string() {
        let err = LnurlErrorResponse::new(format!("User '{}' not found", "bob"));
        assert_eq!(err.reason, "User 'bob' not found");
    }

    // ─── JSON serialization tests ──────────────────────────────────────────

    #[test]
    fn test_lnurl_pay_response_serialization() {
        let resp = LnurlPayResponse {
            callback: "https://example.com/callback/mint".to_string(),
            max_sendable: 1_000_000_000,
            min_sendable: 1_000,
            metadata: build_metadata("mint", "example.com"),
            tag: "payRequest".to_string(),
            comment_allowed: Some(140),
        };
        let json = serde_json::to_value(&resp).unwrap();
        assert_eq!(json["tag"], "payRequest");
        assert_eq!(json["minSendable"], 1_000);
        assert_eq!(json["maxSendable"], 1_000_000_000);
        assert_eq!(json["commentAllowed"], 140);
        assert!(json["callback"].as_str().unwrap().contains("/callback/mint"));
    }

    #[test]
    fn test_lnurl_pay_response_no_comment() {
        let resp = LnurlPayResponse {
            callback: "https://example.com/callback/mint".to_string(),
            max_sendable: 1_000_000,
            min_sendable: 1_000,
            metadata: "[]".to_string(),
            tag: "payRequest".to_string(),
            comment_allowed: None,
        };
        let json = serde_json::to_value(&resp).unwrap();
        // commentAllowed should be absent when None
        assert!(json.get("commentAllowed").is_none());
    }

    #[test]
    fn test_callback_response_serialization() {
        let resp = LnurlCallbackResponse {
            pr: "lnbc10u1p...".to_string(),
            routes: vec![],
            success_action: Some(SuccessAction {
                tag: "message".to_string(),
                message: "Thanks!".to_string(),
            }),
            verify: Some("https://example.com/verify/mint/abc123".to_string()),
        };
        let json = serde_json::to_value(&resp).unwrap();
        assert_eq!(json["pr"], "lnbc10u1p...");
        assert_eq!(json["routes"], serde_json::json!([]));
        assert_eq!(json["successAction"]["tag"], "message");
        assert_eq!(json["successAction"]["message"], "Thanks!");
        assert!(json["verify"].as_str().unwrap().contains("/verify/"));
    }

    #[test]
    fn test_callback_response_no_optionals() {
        let resp = LnurlCallbackResponse {
            pr: "lnbc...".to_string(),
            routes: vec![],
            success_action: None,
            verify: None,
        };
        let json = serde_json::to_value(&resp).unwrap();
        assert!(json.get("successAction").is_none());
        assert!(json.get("verify").is_none());
    }

    #[test]
    fn test_verify_response_settled() {
        let resp = VerifyResponse {
            settled: true,
            preimage: Some("deadbeef".to_string()),
        };
        let json = serde_json::to_value(&resp).unwrap();
        assert_eq!(json["settled"], true);
        assert_eq!(json["preimage"], "deadbeef");
    }

    #[test]
    fn test_verify_response_unsettled() {
        let resp = VerifyResponse {
            settled: false,
            preimage: None,
        };
        let json = serde_json::to_value(&resp).unwrap();
        assert_eq!(json["settled"], false);
        assert!(json.get("preimage").is_none());
    }

    // ─── Handler tests: get_lnurl_pay ──────────────────────────────────────

    #[tokio::test]
    async fn test_lnurl_pay_unknown_user() {
        let state = test_state().await;
        let app = build_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/.well-known/lnurlp/unknownuser")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let json = response_body_json(response).await;
        assert_eq!(json["status"], "ERROR");
        assert!(json["reason"].as_str().unwrap().contains("unknownuser"));
    }

    #[tokio::test]
    async fn test_lnurl_pay_known_user() {
        let state = test_state().await;
        let app = build_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/.well-known/lnurlp/testmint")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let json = response_body_json(response).await;
        assert_eq!(json["tag"], "payRequest");
        assert_eq!(json["minSendable"], 1_000);
        assert_eq!(json["maxSendable"], 1_000_000_000);
        assert_eq!(json["commentAllowed"], 140);
        assert!(json["callback"]
            .as_str()
            .unwrap()
            .contains("test.example.com"));
        assert!(json["callback"]
            .as_str()
            .unwrap()
            .contains("/lnurlp/callback/testmint"));

        // Verify metadata is valid JSON array
        let metadata_str = json["metadata"].as_str().unwrap();
        let metadata_val: serde_json::Value =
            serde_json::from_str(metadata_str).unwrap();
        assert!(metadata_val.is_array());
    }

    #[tokio::test]
    async fn test_lnurl_pay_comment_allowed_zero() {
        // Test that comment_allowed=0 omits the field
        let mut config = test_config();
        config.comment_allowed = 0;

        let iroh_client = IrohClient::new().await.unwrap();
        let mint_endpoint_id = iroh_client.id();
        let state = AppState {
            config: Arc::new(config),
            iroh_client: Arc::new(iroh_client),
            mint_endpoint_id,
        };
        let app = build_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/.well-known/lnurlp/testmint")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let json = response_body_json(response).await;
        assert!(json.get("commentAllowed").is_none());
    }

    // ─── Handler tests: get_callback ───────────────────────────────────────

    #[tokio::test]
    async fn test_callback_unknown_user() {
        let state = test_state().await;
        let app = build_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/lnurlp/callback/nobody?amount=10000")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let json = response_body_json(response).await;
        assert_eq!(json["status"], "ERROR");
        assert!(json["reason"].as_str().unwrap().contains("nobody"));
    }

    #[tokio::test]
    async fn test_callback_amount_below_min() {
        let state = test_state().await;
        let app = build_router(state);

        // min_sendable_msat is 1000, so 999 should fail
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/lnurlp/callback/testmint?amount=999")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let json = response_body_json(response).await;
        assert_eq!(json["status"], "ERROR");
        assert!(json["reason"].as_str().unwrap().contains("below minimum"));
    }

    #[tokio::test]
    async fn test_callback_amount_at_min_boundary() {
        let state = test_state().await;
        let app = build_router(state);

        // Exactly at minimum should pass validation (will fail at Iroh connect)
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/lnurlp/callback/testmint?amount=1000")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        // Should get past validation to the Iroh connect step
        // (SERVICE_UNAVAILABLE because connecting to self won't work for RPC)
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn test_callback_amount_above_max() {
        let state = test_state().await;
        let app = build_router(state);

        // max_sendable_msat is 1_000_000_000, so 1_000_000_001 should fail
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/lnurlp/callback/testmint?amount=1000000001")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let json = response_body_json(response).await;
        assert_eq!(json["status"], "ERROR");
        assert!(json["reason"].as_str().unwrap().contains("exceeds maximum"));
    }

    #[tokio::test]
    async fn test_callback_amount_at_max_boundary() {
        let state = test_state().await;
        let app = build_router(state);

        // Exactly at maximum should pass validation
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/lnurlp/callback/testmint?amount=1000000000")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        // Should get past validation to the Iroh connect step
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn test_callback_missing_amount_param() {
        let state = test_state().await;
        let app = build_router(state);

        // No amount query parameter — axum should return 400 (failed to deserialize query)
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/lnurlp/callback/testmint")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        // axum returns 422 (Unprocessable Entity) for query deserialization failures
        assert!(
            response.status() == StatusCode::BAD_REQUEST
                || response.status() == StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    #[tokio::test]
    async fn test_callback_valid_reaches_iroh() {
        let state = test_state().await;
        let app = build_router(state);

        // A valid amount in range — should pass all validation and reach Iroh connect
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/lnurlp/callback/testmint?amount=50000")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        // Validation passed, but connecting to self via Iroh fails
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let json = response_body_json(response).await;
        assert_eq!(json["status"], "ERROR");
        assert!(
            json["reason"].as_str().unwrap().contains("unreachable")
                || json["reason"].as_str().unwrap().contains("stream")
        );
    }

    // ─── Handler tests: get_verify ─────────────────────────────────────────

    #[tokio::test]
    async fn test_verify_unknown_user() {
        let state = test_state().await;
        let app = build_router(state);

        let hash = "a".repeat(64); // valid 32-byte hex
        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/lnurlp/verify/nobody/{}", hash))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let json = response_body_json(response).await;
        assert_eq!(json["status"], "ERROR");
        assert!(json["reason"].as_str().unwrap().contains("nobody"));
    }

    #[tokio::test]
    async fn test_verify_invalid_hex() {
        let state = test_state().await;
        let app = build_router(state);

        // "zzzz..." is not valid hex
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/lnurlp/verify/testmint/zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let json = response_body_json(response).await;
        assert_eq!(json["status"], "ERROR");
        assert!(json["reason"].as_str().unwrap().contains("Invalid payment hash hex"));
    }

    #[tokio::test]
    async fn test_verify_wrong_length_short() {
        let state = test_state().await;
        let app = build_router(state);

        // Valid hex but only 16 bytes (32 hex chars) instead of 32 bytes (64 hex chars)
        let short_hash = "ab".repeat(16); // 32 hex chars = 16 bytes
        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/lnurlp/verify/testmint/{}", short_hash))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let json = response_body_json(response).await;
        assert_eq!(json["status"], "ERROR");
        assert!(json["reason"].as_str().unwrap().contains("32 bytes"));
    }

    #[tokio::test]
    async fn test_verify_wrong_length_long() {
        let state = test_state().await;
        let app = build_router(state);

        // Valid hex but 33 bytes (66 hex chars)
        let long_hash = "ab".repeat(33); // 66 hex chars = 33 bytes
        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/lnurlp/verify/testmint/{}", long_hash))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let json = response_body_json(response).await;
        assert_eq!(json["status"], "ERROR");
        assert!(json["reason"].as_str().unwrap().contains("32 bytes"));
    }

    #[tokio::test]
    async fn test_verify_valid_reaches_iroh() {
        let state = test_state().await;
        let app = build_router(state);

        // Valid 32-byte hex payment hash
        let valid_hash = "ab".repeat(32); // 64 hex chars = 32 bytes
        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/lnurlp/verify/testmint/{}", valid_hash))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        // Validation passed, Iroh connect fails
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let json = response_body_json(response).await;
        assert_eq!(json["status"], "ERROR");
    }

    // ─── Handler tests: health ─────────────────────────────────────────────

    #[tokio::test]
    async fn test_health_endpoint() {
        let state = test_state().await;
        let app = build_router(state);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let json = response_body_json(response).await;
        assert_eq!(json["status"], "ok");
        // mint_reachable will be false since we're connecting to self
        assert_eq!(json["mint_reachable"], false);
    }
}
