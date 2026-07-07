//! Boltz swap HTTP endpoints for Hashboard GUI interaction.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use crate::boltz::types::{BoltzInfoResponse, SwapRecord};
use crate::boltz::BoltzService;

/// Shared state for Boltz HTTP handlers.
#[derive(Clone)]
pub struct BoltzState {
    pub service: Arc<BoltzService>,
}

/// Request body for creating a reverse swap.
#[derive(Debug, Deserialize)]
pub struct CreateReverseRequest {
    pub amount_sats: u64,
}

/// Request body for creating a submarine swap.
#[derive(Debug, Deserialize)]
pub struct CreateSubmarineRequest {
    pub invoice: String,
}

pub fn boltz_routes(state: BoltzState) -> Router {
    Router::new()
        .route("/v1/boltz/info", get(boltz_info))
        .route("/v1/boltz/swaps", get(list_swaps))
        .route("/v1/boltz/swap/reverse", post(create_reverse_swap))
        .route("/v1/boltz/swap/submarine", post(create_submarine_swap))
        .route("/v1/boltz/swap/{id}", get(get_swap_status))
        .with_state(state)
}

async fn boltz_info(State(state): State<BoltzState>) -> Json<BoltzInfoResponse> {
    Json(state.service.get_info().await)
}

async fn list_swaps(
    State(state): State<BoltzState>,
) -> Result<Json<Vec<SwapRecord>>, axum::http::StatusCode> {
    state
        .service
        .list_swaps(false)
        .map(Json)
        .map_err(|_| axum::http::StatusCode::INTERNAL_SERVER_ERROR)
}

async fn create_reverse_swap(
    State(state): State<BoltzState>,
    Json(req): Json<CreateReverseRequest>,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    match state.service.create_reverse_swap(req.amount_sats).await {
        Ok(created) => Ok(Json(serde_json::to_value(created).unwrap())),
        Err(e) => {
            tracing::warn!(error = %e, "Failed to create reverse swap");
            Err(axum::http::StatusCode::BAD_REQUEST)
        }
    }
}

async fn create_submarine_swap(
    State(state): State<BoltzState>,
    Json(req): Json<CreateSubmarineRequest>,
) -> Result<Json<serde_json::Value>, axum::http::StatusCode> {
    match state.service.create_submarine_swap(&req.invoice).await {
        Ok(created) => Ok(Json(serde_json::to_value(created).unwrap())),
        Err(e) => {
            tracing::warn!(error = %e, "Failed to create submarine swap");
            Err(axum::http::StatusCode::BAD_REQUEST)
        }
    }
}

async fn get_swap_status(
    State(state): State<BoltzState>,
    Path(id): Path<String>,
) -> Result<Json<SwapRecord>, axum::http::StatusCode> {
    match state.service.get_swap(&id) {
        Ok(Some(swap)) => Ok(Json(swap)),
        Ok(None) => Err(axum::http::StatusCode::NOT_FOUND),
        Err(_) => Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
    }
}
