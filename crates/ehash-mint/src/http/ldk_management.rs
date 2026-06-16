//! LDK Lightning channel management HTTP endpoints.
//!
//! Provides REST API for managing Lightning Network channels, peers,
//! and on-chain wallet operations through the LDK node.

use std::str::FromStr;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ldk_node::bitcoin::secp256k1::PublicKey;
use ldk_node::lightning::ln::msgs::SocketAddress;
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

// ─── Router ──────────────────────────────────────────────────────────────────

/// Create the LDK management router mounted under /v1/ldk/.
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
        .with_state(state)
}
