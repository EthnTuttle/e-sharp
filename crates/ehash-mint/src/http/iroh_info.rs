//! Iroh connectivity info + operator pairing endpoints.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock};

use ehash_iroh::admission::AdmissionPolicy;

/// Response from GET /v1/iroh/info.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrohInfoResponse {
    pub node_id: String,
}

/// Shared state for the Iroh info endpoint.
///
/// Populated asynchronously after the Iroh endpoint binds.
#[derive(Clone, Default)]
pub struct IrohInfoState {
    inner: Arc<RwLock<Option<IrohInfoResponse>>>,
}

impl IrohInfoState {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn set(&self, node_id: String) {
        let mut guard = self.inner.write().await;
        *guard = Some(IrohInfoResponse { node_id });
    }

    pub async fn get(&self) -> Option<IrohInfoResponse> {
        self.inner.read().await.clone()
    }
}

/// GET /v1/iroh/info
pub async fn get_iroh_info(
    State(state): State<IrohInfoState>,
) -> Result<Json<IrohInfoResponse>, StatusCode> {
    match state.get().await {
        Some(info) => Ok(Json(info)),
        None => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

// ─── Operator pairing endpoint ─────────────────────────────────────────────

/// Operator-facing state for minting Iroh pair tokens.
///
/// Holds the SAME [`AdmissionPolicy`] instance that the Iroh accept loop uses
/// to validate incoming `pair` requests, so a token generated here is exactly
/// the token the accept loop will accept. This is the single source of truth —
/// there is no separate token store.
#[derive(Clone)]
pub struct IrohPairingState {
    admission: Arc<Mutex<AdmissionPolicy>>,
    node_id: IrohInfoState,
}

impl IrohPairingState {
    pub fn new(admission: Arc<Mutex<AdmissionPolicy>>, node_id: IrohInfoState) -> Self {
        Self { admission, node_id }
    }
}

/// Response from POST /v1/iroh/pair-token: a fresh one-time pair token plus
/// the mint's NodeId, ready to be encoded into a pairing QR/URI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairTokenResponse {
    /// One-time pair token (32-byte hex), valid for 10 minutes.
    pub pair_token: String,
    /// The mint's Iroh NodeId, if the endpoint has bound.
    pub node_id: Option<String>,
    /// Ready-to-render pairing URI: `ehash://connect?ticket=<node_id>&pair=<token>`.
    pub pairing_uri: Option<String>,
}

/// POST /v1/iroh/pair-token
///
/// Operator-only: mints a one-time pair token registered with the admission
/// policy. A new miner/mobile client presents this token via the `pair` RPC to
/// add itself to the allowlist. Guarded by the same operator trust model as the
/// other management endpoints (LDK/LNURL) — network-level operator access.
pub async fn post_iroh_pair_token(
    State(state): State<IrohPairingState>,
) -> Result<Json<PairTokenResponse>, StatusCode> {
    let pair_token = state.admission.lock().await.generate_pair_token();
    let node_id = state.node_id.get().await.map(|info| info.node_id);
    let pairing_uri = node_id
        .as_ref()
        .map(|id| crate::mobile::qr::build_pairing_uri(id, &pair_token));

    tracing::info!("Operator minted a new Iroh pair token");
    Ok(Json(PairTokenResponse {
        pair_token,
        node_id,
        pairing_uri,
    }))
}
