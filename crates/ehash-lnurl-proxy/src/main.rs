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

    let app = Router::new()
        .route("/.well-known/lnurlp/{name}", get(get_lnurl_pay))
        .route("/lnurlp/callback/{name}", get(get_callback))
        .route("/lnurlp/verify/{name}/{payment_hash}", get(get_verify))
        .route("/health", get(get_health))
        .with_state(state);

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
