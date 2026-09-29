//! LDK Lightning channel management HTTP endpoints.
//!
//! Provides REST API for managing Lightning Network channels, peers,
//! and on-chain wallet operations through the LDK node.

use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{ConnectInfo, Query, Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ldk_node::bitcoin::secp256k1::PublicKey;
use ldk_node::lightning::ln::msgs::SocketAddress;
use ldk_node::payment::{PaymentDirection, PaymentKind, PaymentStatus};
use ldk_node::UserChannelId;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use cdk_ldk_node::CdkLdkNode;

// ─── State ───────────────────────────────────────────────────────────────────

/// Shared state for LDK management endpoints.
#[derive(Clone)]
pub struct LdkManagementState {
    /// The LDK node for channel and peer management.
    pub ldk_node: Arc<CdkLdkNode>,
}

// ─── Request/Response types ──────────────────────────────────────────────────

/// Response containing node information.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeInfoResponse {
    pub node_id: String,
    pub listen_addresses: Vec<String>,
    pub num_channels: usize,
    pub onchain_balance_sats: u64,
    pub ln_balance_sats: u64,
}

/// Response containing a list of channels.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelResponse {
    pub channels: Vec<ChannelEntry>,
}

/// A single channel entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelEntry {
    pub channel_id: String,
    pub user_channel_id: String,
    pub counterparty_node_id: String,
    pub capacity_sats: u64,
    pub local_balance_msat: u64,
    pub inbound_capacity_msat: u64,
    pub is_usable: bool,
    pub is_ready: bool,
}

/// A single peer entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerEntry {
    pub node_id: String,
    pub address: String,
    pub is_connected: bool,
}

/// Response containing a list of peers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerResponse {
    pub peers: Vec<PeerEntry>,
}

/// Request to connect to a peer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectPeerRequest {
    /// Hex-encoded public key of the peer.
    pub node_id: String,
    /// Socket address in format "host:port".
    pub address: String,
}

/// Request to open a channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenChannelRequest {
    /// Hex-encoded public key of the peer.
    pub node_id: String,
    /// Socket address in format "host:port".
    pub address: String,
    /// Channel capacity in satoshis.
    pub amount_sats: u64,
    /// Amount to push to the counterparty in millisatoshis.
    #[serde(default)]
    pub push_msat: Option<u64>,
    /// Whether to announce the channel to the network.
    #[serde(default)]
    pub announce: Option<bool>,
}

/// Request to close a channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloseChannelRequest {
    /// User channel ID (u128 as string).
    pub user_channel_id: String,
    /// Hex-encoded public key of the counterparty.
    pub counterparty_node_id: String,
    /// If true, force close the channel.
    #[serde(default)]
    pub force: Option<bool>,
}

/// Response containing an on-chain address.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddressResponse {
    pub address: String,
}

/// Response containing balance information.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BalanceResponse {
    pub spendable_onchain_sats: u64,
    pub total_onchain_sats: u64,
    pub ln_balance_sats: u64,
}

/// Error response for management endpoints.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub error: String,
}

/// Query parameters for the payments list endpoint.
#[derive(Debug, Deserialize)]
pub struct PaymentsQuery {
    /// Filter: "all", "inbound", "outbound", or "failed".
    #[serde(default = "default_filter")]
    pub filter: String,
    /// Page number (1-indexed).
    #[serde(default = "default_page")]
    pub page: u32,
    /// Results per page.
    #[serde(default = "default_per_page")]
    pub per_page: u32,
}

fn default_filter() -> String {
    "all".to_string()
}
fn default_page() -> u32 {
    1
}
fn default_per_page() -> u32 {
    25
}

/// Response containing a paginated list of payments.
#[derive(Debug, Clone, Serialize)]
pub struct PaymentsResponse {
    pub payments: Vec<PaymentEntry>,
    pub total_count: usize,
    pub page: u32,
    pub per_page: u32,
}

/// A single payment entry.
#[derive(Debug, Clone, Serialize)]
pub struct PaymentEntry {
    pub payment_id: String,
    pub direction: String,
    pub amount_msat: Option<u64>,
    pub status: String,
    pub kind: String,
    pub timestamp: Option<u64>,
    pub payment_hash: Option<String>,
}

/// Response containing payment summary/aggregates.
#[derive(Debug, Clone, Serialize)]
pub struct PaymentsSummaryResponse {
    pub inbound_24h_msat: u64,
    pub outbound_24h_msat: u64,
    pub total_inbound_msat: u64,
    pub total_outbound_msat: u64,
    pub total_count: usize,
}

/// Response containing liquidity summary across channels.
#[derive(Debug, Clone, Serialize)]
pub struct LiquiditySummaryResponse {
    pub total_capacity_sats: u64,
    pub total_local_sats: u64,
    pub total_remote_sats: u64,
    pub outbound_ratio: f32,
    pub channels_low_local: u32,
    pub channels_low_remote: u32,
}

/// Request to send an on-chain payment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendOnchainRequest {
    /// Bitcoin address to send to.
    pub address: String,
    /// Amount in satoshis to send.
    pub amount_sats: u64,
}

// ─── Handlers ────────────────────────────────────────────────────────────────

/// GET /v1/ldk/info
///
/// Returns node identity, listening addresses, channel count, and balances.
pub async fn get_node_info(
    State(state): State<LdkManagementState>,
) -> Result<Json<NodeInfoResponse>, (StatusCode, Json<ErrorResponse>)> {
    let node = state.ldk_node.node();

    let node_id = node.node_id().to_string();
    let listen_addresses: Vec<String> = node
        .listening_addresses()
        .unwrap_or_default()
        .iter()
        .map(|a| a.to_string())
        .collect();
    let num_channels = node.list_channels().len();
    let balances = node.list_balances();

    Ok(Json(NodeInfoResponse {
        node_id,
        listen_addresses,
        num_channels,
        onchain_balance_sats: balances.total_onchain_balance_sats,
        ln_balance_sats: balances.total_lightning_balance_sats,
    }))
}

/// GET /v1/ldk/channels
///
/// Returns all channels with their details.
pub async fn get_channels(
    State(state): State<LdkManagementState>,
) -> Json<ChannelResponse> {
    let node = state.ldk_node.node();
    let channels = node.list_channels();

    let entries: Vec<ChannelEntry> = channels
        .iter()
        .map(|c| ChannelEntry {
            channel_id: c.channel_id.to_string(),
            user_channel_id: c.user_channel_id.0.to_string(),
            counterparty_node_id: c.counterparty_node_id.to_string(),
            capacity_sats: c.channel_value_sats,
            local_balance_msat: c.outbound_capacity_msat,
            inbound_capacity_msat: c.inbound_capacity_msat,
            is_usable: c.is_usable,
            is_ready: c.is_channel_ready,
        })
        .collect();

    Json(ChannelResponse { channels: entries })
}

/// GET /v1/ldk/peers
///
/// Returns all known peers.
pub async fn get_peers(
    State(state): State<LdkManagementState>,
) -> Json<PeerResponse> {
    let node = state.ldk_node.node();
    let peers = node.list_peers();

    let entries: Vec<PeerEntry> = peers
        .iter()
        .map(|p| PeerEntry {
            node_id: p.node_id.to_string(),
            address: p.address.to_string(),
            is_connected: p.is_connected,
        })
        .collect();

    Json(PeerResponse { peers: entries })
}

/// POST /v1/ldk/peers/connect
///
/// Connect to a Lightning peer.
pub async fn post_connect_peer(
    State(state): State<LdkManagementState>,
    Json(req): Json<ConnectPeerRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    let pubkey = PublicKey::from_str(&req.node_id).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: format!("Invalid node_id: {}", e),
            }),
        )
    })?;

    let socket_addr = SocketAddress::from_str(&req.address).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: format!("Invalid address: {}", e),
            }),
        )
    })?;

    state
        .ldk_node
        .node()
        .connect(pubkey, socket_addr, true)
        .map_err(|e| {
            warn!(error = %e, peer = %pubkey, "Failed to connect to peer");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    error: format!("Failed to connect: {}", e),
                }),
            )
        })?;

    info!(peer = %pubkey, "Connected to peer");
    Ok(Json(serde_json::json!({
        "status": "connected",
        "node_id": pubkey.to_string()
    })))
}

/// POST /v1/ldk/channels/open
///
/// Open a new Lightning channel.
pub async fn post_open_channel(
    State(state): State<LdkManagementState>,
    Json(req): Json<OpenChannelRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    let pubkey = PublicKey::from_str(&req.node_id).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: format!("Invalid node_id: {}", e),
            }),
        )
    })?;

    let socket_addr = SocketAddress::from_str(&req.address).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: format!("Invalid address: {}", e),
            }),
        )
    })?;

    let node = state.ldk_node.node();

    // Connect to the peer first
    node.connect(pubkey, socket_addr.clone(), true).map_err(|e| {
        warn!(error = %e, peer = %pubkey, "Failed to connect to peer for channel open");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: format!("Failed to connect to peer: {}", e),
            }),
        )
    })?;

    let announce = req.announce.unwrap_or(true);
    let user_channel_id = if announce {
        node.open_announced_channel(pubkey, socket_addr, req.amount_sats, req.push_msat, None)
    } else {
        node.open_channel(pubkey, socket_addr, req.amount_sats, req.push_msat, None)
    }
    .map_err(|e| {
        warn!(error = %e, peer = %pubkey, amount = req.amount_sats, "Failed to open channel");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: format!("Failed to open channel: {}", e),
            }),
        )
    })?;

    info!(
        peer = %pubkey,
        amount_sats = req.amount_sats,
        user_channel_id = user_channel_id.0,
        "Channel opening initiated"
    );

    Ok(Json(serde_json::json!({
        "status": "opening",
        "user_channel_id": user_channel_id.0.to_string()
    })))
}

/// POST /v1/ldk/channels/close
///
/// Close a Lightning channel (cooperative or force).
pub async fn post_close_channel(
    State(state): State<LdkManagementState>,
    Json(req): Json<CloseChannelRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    let counterparty = PublicKey::from_str(&req.counterparty_node_id).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: format!("Invalid counterparty_node_id: {}", e),
            }),
        )
    })?;

    let channel_id_u128: u128 = req.user_channel_id.parse().map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: format!("Invalid user_channel_id (expected u128): {}", e),
            }),
        )
    })?;

    let user_channel_id = UserChannelId(channel_id_u128);
    let node = state.ldk_node.node();
    let force = req.force.unwrap_or(false);

    if force {
        node.force_close_channel(&user_channel_id, counterparty, None)
            .map_err(|e| {
                warn!(
                    error = %e,
                    channel = channel_id_u128,
                    peer = %counterparty,
                    "Failed to force close channel"
                );
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ErrorResponse {
                        error: format!("Failed to force close channel: {}", e),
                    }),
                )
            })?;
        info!(
            channel = channel_id_u128,
            peer = %counterparty,
            "Force close initiated"
        );
        Ok(Json(serde_json::json!({
            "status": "force_closing",
            "user_channel_id": req.user_channel_id
        })))
    } else {
        node.close_channel(&user_channel_id, counterparty)
            .map_err(|e| {
                warn!(
                    error = %e,
                    channel = channel_id_u128,
                    peer = %counterparty,
                    "Failed to close channel"
                );
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ErrorResponse {
                        error: format!("Failed to close channel: {}", e),
                    }),
                )
            })?;
        info!(
            channel = channel_id_u128,
            peer = %counterparty,
            "Cooperative close initiated"
        );
        Ok(Json(serde_json::json!({
            "status": "closing",
            "user_channel_id": req.user_channel_id
        })))
    }
}

/// GET /v1/ldk/wallet/address
///
/// Generate a new on-chain funding address.
pub async fn get_onchain_address(
    State(state): State<LdkManagementState>,
) -> Result<Json<AddressResponse>, (StatusCode, Json<ErrorResponse>)> {
    let node = state.ldk_node.node();
    let address = node.onchain_payment().new_address().map_err(|e| {
        warn!(error = %e, "Failed to generate on-chain address");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: format!("Failed to generate address: {}", e),
            }),
        )
    })?;

    Ok(Json(AddressResponse {
        address: address.to_string(),
    }))
}

/// GET /v1/ldk/wallet/balance
///
/// Returns on-chain and Lightning balance information.
pub async fn get_onchain_balance(
    State(state): State<LdkManagementState>,
) -> Json<BalanceResponse> {
    let node = state.ldk_node.node();
    let balances = node.list_balances();

    Json(BalanceResponse {
        spendable_onchain_sats: balances.spendable_onchain_balance_sats,
        total_onchain_sats: balances.total_onchain_balance_sats,
        ln_balance_sats: balances.total_lightning_balance_sats,
    })
}

/// GET /v1/ldk/payments
///
/// Returns a paginated, filtered list of payments.
pub async fn get_payments(
    State(state): State<LdkManagementState>,
    Query(params): Query<PaymentsQuery>,
) -> Result<Json<PaymentsResponse>, (StatusCode, Json<ErrorResponse>)> {
    let node = state.ldk_node.node();
    let all_payments = node.list_payments();

    // Filter payments based on query param
    let filtered: Vec<_> = all_payments
        .into_iter()
        .filter(|p| match params.filter.as_str() {
            "inbound" => p.direction == PaymentDirection::Inbound,
            "outbound" => p.direction == PaymentDirection::Outbound,
            "failed" => p.status == PaymentStatus::Failed,
            _ => true, // "all" or any other value
        })
        .collect();

    let total_count = filtered.len();
    let page = params.page.max(1);
    let per_page = params.per_page.max(1).min(100);
    let start = ((page - 1) * per_page) as usize;
    let end = (start + per_page as usize).min(total_count);

    let page_items = if start < total_count {
        &filtered[start..end]
    } else {
        &[]
    };

    let payments: Vec<PaymentEntry> = page_items
        .iter()
        .map(|p| {
            let direction = match p.direction {
                PaymentDirection::Inbound => "inbound",
                PaymentDirection::Outbound => "outbound",
            }
            .to_string();

            let status = match p.status {
                PaymentStatus::Pending => "pending",
                PaymentStatus::Succeeded => "succeeded",
                PaymentStatus::Failed => "failed",
            }
            .to_string();

            let (kind, payment_hash) = match &p.kind {
                PaymentKind::Bolt11 { hash, .. } => {
                    ("bolt11".to_string(), Some(hex::encode(hash.0)))
                }
                PaymentKind::Bolt11Jit { hash, .. } => {
                    ("bolt11".to_string(), Some(hex::encode(hash.0)))
                }
                PaymentKind::Bolt12Offer { hash, .. } => {
                    ("bolt12".to_string(), hash.as_ref().map(|h| hex::encode(h.0)))
                }
                PaymentKind::Bolt12Refund { hash, .. } => {
                    ("bolt12".to_string(), hash.as_ref().map(|h| hex::encode(h.0)))
                }
                PaymentKind::Spontaneous { hash, .. } => {
                    ("spontaneous".to_string(), Some(hex::encode(hash.0)))
                }
                PaymentKind::Onchain { .. } => ("onchain".to_string(), None),
            };

            PaymentEntry {
                payment_id: hex::encode(p.id.0),
                direction,
                amount_msat: p.amount_msat,
                status,
                kind,
                timestamp: Some(p.latest_update_timestamp),
                payment_hash,
            }
        })
        .collect();

    Ok(Json(PaymentsResponse {
        payments,
        total_count,
        page,
        per_page,
    }))
}

/// GET /v1/ldk/payments/summary
///
/// Returns aggregate payment statistics.
pub async fn get_payments_summary(
    State(state): State<LdkManagementState>,
) -> Json<PaymentsSummaryResponse> {
    let node = state.ldk_node.node();
    let all_payments = node.list_payments();

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let cutoff_24h = now.saturating_sub(86400);

    let mut inbound_24h_msat: u64 = 0;
    let mut outbound_24h_msat: u64 = 0;
    let mut total_inbound_msat: u64 = 0;
    let mut total_outbound_msat: u64 = 0;

    for p in &all_payments {
        if p.status != PaymentStatus::Succeeded {
            continue;
        }
        let amount = p.amount_msat.unwrap_or(0);
        match p.direction {
            PaymentDirection::Inbound => {
                total_inbound_msat += amount;
                if p.latest_update_timestamp >= cutoff_24h {
                    inbound_24h_msat += amount;
                }
            }
            PaymentDirection::Outbound => {
                total_outbound_msat += amount;
                if p.latest_update_timestamp >= cutoff_24h {
                    outbound_24h_msat += amount;
                }
            }
        }
    }

    Json(PaymentsSummaryResponse {
        inbound_24h_msat,
        outbound_24h_msat,
        total_inbound_msat,
        total_outbound_msat,
        total_count: all_payments.len(),
    })
}

/// GET /v1/ldk/liquidity/summary
///
/// Returns aggregate liquidity information across all channels.
pub async fn get_liquidity_summary(
    State(state): State<LdkManagementState>,
) -> Json<LiquiditySummaryResponse> {
    let node = state.ldk_node.node();
    let channels = node.list_channels();

    let mut total_capacity_sats: u64 = 0;
    let mut total_local_sats: u64 = 0;
    let mut total_remote_sats: u64 = 0;
    let mut channels_low_local: u32 = 0;
    let mut channels_low_remote: u32 = 0;

    for c in &channels {
        let capacity = c.channel_value_sats;
        let local_msat = c.outbound_capacity_msat;
        let remote_msat = c.inbound_capacity_msat;
        let local_sats = local_msat / 1000;
        let remote_sats = remote_msat / 1000;

        total_capacity_sats += capacity;
        total_local_sats += local_sats;
        total_remote_sats += remote_sats;

        // Low local: local balance < 10% of capacity
        if local_sats < capacity / 10 {
            channels_low_local += 1;
        }
        // Low remote: remote balance < 10% of capacity
        if remote_sats < capacity / 10 {
            channels_low_remote += 1;
        }
    }

    let outbound_ratio = if total_capacity_sats > 0 {
        total_local_sats as f32 / total_capacity_sats as f32
    } else {
        0.0
    };

    Json(LiquiditySummaryResponse {
        total_capacity_sats,
        total_local_sats,
        total_remote_sats,
        outbound_ratio,
        channels_low_local,
        channels_low_remote,
    })
}

/// POST /v1/ldk/wallet/send
///
/// Send an on-chain payment to the specified address.
pub async fn post_wallet_send(
    State(state): State<LdkManagementState>,
    Json(req): Json<SendOnchainRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    use ldk_node::bitcoin::Address;

    let unchecked_address: Address<ldk_node::bitcoin::address::NetworkUnchecked> =
        req.address.parse().map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    error: format!("Invalid address: {}", e),
                }),
            )
        })?;

    let address = unchecked_address.assume_checked();

    let node = state.ldk_node.node();
    let txid = node
        .onchain_payment()
        .send_to_address(&address, req.amount_sats, None)
        .map_err(|e| {
            warn!(error = %e, address = %req.address, amount = req.amount_sats, "Failed to send on-chain");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    error: format!("Failed to send: {}", e),
                }),
            )
        })?;

    info!(
        txid = %txid,
        address = %req.address,
        amount_sats = req.amount_sats,
        "On-chain payment sent"
    );

    Ok(Json(serde_json::json!({
        "status": "ok",
        "txid": txid.to_string()
    })))
}

// ─── Router ──────────────────────────────────────────────────────────────────

/// Refuse a request whose TCP peer is not a loopback address.
///
/// These routes move funds (on-chain send, channel open/close) and have no
/// other authentication, while the mint's HTTP port is public. Operators
/// reach them locally or through an SSH tunnel. A reverse proxy on the same
/// host makes every request look local, so it must not forward `/v1/ldk/`.
/// Needs the server to be run with `ConnectInfo<SocketAddr>`.
async fn loopback_only(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Response {
    if peer.ip().is_loopback() {
        next.run(req).await
    } else {
        warn!(%peer, path = %req.uri().path(), "Refused non-loopback LDK management request");
        StatusCode::FORBIDDEN.into_response()
    }
}

/// Create the LDK management router mounted under /v1/ldk/, reachable only
/// from loopback (see [`loopback_only`]).
pub fn ldk_management_routes(state: LdkManagementState) -> Router {
    Router::new()
        .route("/v1/ldk/info", get(get_node_info))
        .route("/v1/ldk/channels", get(get_channels))
        .route("/v1/ldk/channels/open", post(post_open_channel))
        .route("/v1/ldk/channels/close", post(post_close_channel))
        .route("/v1/ldk/peers", get(get_peers))
        .route("/v1/ldk/peers/connect", post(post_connect_peer))
        .route("/v1/ldk/wallet/address", get(get_onchain_address))
        .route("/v1/ldk/wallet/balance", get(get_onchain_balance))
        .route("/v1/ldk/payments", get(get_payments))
        .route("/v1/ldk/payments/summary", get(get_payments_summary))
        .route("/v1/ldk/liquidity/summary", get(get_liquidity_summary))
        .route("/v1/ldk/wallet/send", post(post_wallet_send))
        .with_state(state)
        .layer(axum::middleware::from_fn(loopback_only))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::extract::connect_info::MockConnectInfo;
    use tower::ServiceExt;

    async fn status_from(peer: &str) -> StatusCode {
        let peer: SocketAddr = peer.parse().unwrap();
        let app = Router::new()
            .route("/v1/ldk/wallet/send", post(|| async { "sent" }))
            .layer(axum::middleware::from_fn(loopback_only))
            .layer(MockConnectInfo(peer));
        let request = Request::builder()
            .method("POST")
            .uri("/v1/ldk/wallet/send")
            .body(Body::empty())
            .unwrap();
        app.oneshot(request).await.unwrap().status()
    }

    #[tokio::test]
    async fn test_loopback_only_admits_loopback_peers() {
        assert_eq!(status_from("127.0.0.1:5000").await, StatusCode::OK);
        assert_eq!(status_from("[::1]:5000").await, StatusCode::OK);
    }

    #[tokio::test]
    async fn test_loopback_only_refuses_remote_peers() {
        assert_eq!(status_from("192.168.1.20:5000").await, StatusCode::FORBIDDEN);
        assert_eq!(status_from("[2001:db8::1]:5000").await, StatusCode::FORBIDDEN);
    }
}
