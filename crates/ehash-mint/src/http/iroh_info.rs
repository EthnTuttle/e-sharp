//! Iroh connectivity info endpoint.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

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
