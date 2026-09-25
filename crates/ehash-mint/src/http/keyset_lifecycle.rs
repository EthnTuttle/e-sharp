//! Keyset lifecycle HTTP endpoints.
//!
//! These endpoints allow wallets to query keyset state and
//! determine when/how tokens can be melted for sats.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::keyset::{KeysetLifecycleManager, KeysetState, PayoutTrigger};

/// State for keyset lifecycle endpoints.
#[derive(Clone)]
pub struct KeysetLifecycleState {
    pub manager: Arc<KeysetLifecycleManager>,
}

/// Response for GET /v1/keysets/lifecycle
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeysetLifecycleResponse {
    /// List of keyset lifecycle states
    pub keysets: Vec<KeysetLifecycleInfo>,
}

/// Individual keyset lifecycle info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeysetLifecycleInfo {
    /// Keyset ID (from CDK)
    pub keyset_id: String,
    /// Current state name
    pub state: String,
    /// Difficulty tranche index (indexes into /v1/tranches array)
    pub tranche_index: usize,
    /// Total ehash issued against this keyset
    pub total_issued_ehash: u64,
    /// Total ehash redeemed (for melting keysets)
    pub redeemed_ehash: u64,
    /// Melt info if keyset is in Melting state
    #[serde(skip_serializing_if = "Option::is_none")]
    pub melt_info: Option<MeltInfoResponse>,
    /// Hex hash of the found block this keyset rotated on (Calculating on a
    /// block, or Orphaned), in the byte order the block-found report carried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_hash: Option<String>,
}

/// Hash of the found block a keyset rotated on, if its state records one.
fn block_hash_of(state: &KeysetState) -> Option<String> {
    match state {
        KeysetState::Calculating {
            trigger: PayoutTrigger::BlockFound { block_hash, .. },
            ..
        } => Some(hex::encode(block_hash)),
        KeysetState::Orphaned {
            original_block_hash,
            ..
        } => Some(hex::encode(original_block_hash)),
        _ => None,
    }
}

/// Melt info for a keyset in Melting state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeltInfoResponse {
    /// Sats per ehash (fixed ratio)
    pub ehash_to_sat_ratio: f64,
    /// Total sats available for redemption
    pub available_sats: u64,
    /// Remaining sats (available - redeemed)
    pub remaining_sats: u64,
    /// Minimum melt amount in sats
    pub min_melt_sats: u64,
    /// Block height when keyset entered Melting
    pub entered_at_height: u64,
    /// Block height at which melt window expires
    pub expires_at_height: u64,
    /// Keyset IDs bucketed with this payout (orphaned keysets)
    pub bucketed_keysets: Vec<String>,
}

/// GET /v1/keysets/lifecycle
///
/// List all keysets with their lifecycle state.
pub async fn get_keysets_lifecycle(
    State(state): State<KeysetLifecycleState>,
) -> impl IntoResponse {
    let store = state.manager.store();
    let lifecycles = store.get_all().await;

    let keysets: Vec<KeysetLifecycleInfo> = lifecycles
        .into_iter()
        .map(|lifecycle| {
            let (melt_info, redeemed_ehash) = if let KeysetState::Melting {
                ehash_to_sat_ratio,
                available_sats,
                min_melt_sats,
                entered_at_height,
                bucketed_keysets,
                paid_out_sats,
                redeemed_ehash,
                ..
            } = &lifecycle.state
            {
                let remaining_sats = available_sats.saturating_sub(*paid_out_sats);
                let expires_at_height = entered_at_height + state.manager.config().melting_expiry_blocks;

                (
                    Some(MeltInfoResponse {
                        ehash_to_sat_ratio: *ehash_to_sat_ratio,
                        available_sats: *available_sats,
                        remaining_sats,
                        min_melt_sats: *min_melt_sats,
                        entered_at_height: *entered_at_height,
                        expires_at_height,
                        bucketed_keysets: bucketed_keysets.clone(),
                    }),
                    *redeemed_ehash,
                )
            } else {
                (None, 0)
            };

            KeysetLifecycleInfo {
                keyset_id: lifecycle.keyset_id.clone(),
                state: lifecycle.state.name().to_string(),
                tranche_index: lifecycle.tranche_index,
                total_issued_ehash: lifecycle.total_issued_ehash,
                redeemed_ehash,
                melt_info,
                block_hash: block_hash_of(&lifecycle.state),
            }
        })
        .collect();

    Json(KeysetLifecycleResponse { keysets })
}

/// GET /v1/keysets/lifecycle/{keyset_id}
///
/// Get detailed lifecycle state for a specific keyset.
pub async fn get_keyset_lifecycle(
    State(state): State<KeysetLifecycleState>,
    Path(keyset_id): Path<String>,
) -> impl IntoResponse {
    let store = state.manager.store();

    match store.get(&keyset_id).await {
        Some(lifecycle) => {
            let (melt_info, redeemed_ehash) = if let KeysetState::Melting {
                ehash_to_sat_ratio,
                available_sats,
                min_melt_sats,
                entered_at_height,
                bucketed_keysets,
                paid_out_sats,
                redeemed_ehash,
                ..
            } = &lifecycle.state
            {
                let remaining_sats = available_sats.saturating_sub(*paid_out_sats);
                let expires_at_height = entered_at_height + state.manager.config().melting_expiry_blocks;

                (
                    Some(MeltInfoResponse {
                        ehash_to_sat_ratio: *ehash_to_sat_ratio,
                        available_sats: *available_sats,
                        remaining_sats,
                        min_melt_sats: *min_melt_sats,
                        entered_at_height: *entered_at_height,
                        expires_at_height,
                        bucketed_keysets: bucketed_keysets.clone(),
                    }),
                    *redeemed_ehash,
                )
            } else {
                (None, 0)
            };

            let info = KeysetLifecycleInfo {
                keyset_id: lifecycle.keyset_id.clone(),
                state: lifecycle.state.name().to_string(),
                tranche_index: lifecycle.tranche_index,
                total_issued_ehash: lifecycle.total_issued_ehash,
                redeemed_ehash,
                melt_info,
                block_hash: block_hash_of(&lifecycle.state),
            };

            (StatusCode::OK, Json(info)).into_response()
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Keyset not found" })),
        )
            .into_response(),
    }
}

/// Response for calculating a melt preview
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeltPreviewResponse {
    /// Keyset ID
    pub keyset_id: String,
    /// Input ehash amount
    pub ehash_amount: u64,
    /// Output sat amount (ehash * ratio)
    pub sat_amount: u64,
    /// The ratio used for calculation
    pub ehash_to_sat_ratio: f64,
    /// Whether this melt would be allowed
    pub allowed: bool,
    /// Reason if not allowed
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Request for melt preview
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeltPreviewRequest {
    /// Keyset ID to melt from
    pub keyset_id: String,
    /// Amount of ehash tokens to melt
    pub ehash_amount: u64,
}

/// POST /v1/keysets/melt/preview
///
/// Preview a melt operation without executing it.
/// Returns the sat amount that would be received for the given ehash amount.
pub async fn post_melt_preview(
    State(state): State<KeysetLifecycleState>,
    Json(request): Json<MeltPreviewRequest>,
) -> impl IntoResponse {
    match state.manager.get_melt_info(&request.keyset_id).await {
        Ok(Some(melt_info)) => {
            let sat_amount = (request.ehash_amount as f64 * melt_info.ehash_to_sat_ratio) as u64;

            let (allowed, reason) = if sat_amount < melt_info.min_melt_sats {
                (
                    false,
                    Some(format!(
                        "Output {} sats below minimum {} sats",
                        sat_amount, melt_info.min_melt_sats
                    )),
                )
            } else if sat_amount > melt_info.remaining_sats {
                (
                    false,
                    Some(format!(
                        "Output {} sats exceeds remaining {} sats",
                        sat_amount, melt_info.remaining_sats
                    )),
                )
            } else {
                (true, None)
            };

            let preview = MeltPreviewResponse {
                keyset_id: request.keyset_id,
                ehash_amount: request.ehash_amount,
                sat_amount,
                ehash_to_sat_ratio: melt_info.ehash_to_sat_ratio,
                allowed,
                reason,
            };

            (StatusCode::OK, Json(preview)).into_response()
        }
        Ok(None) => {
            let preview = MeltPreviewResponse {
                keyset_id: request.keyset_id,
                ehash_amount: request.ehash_amount,
                sat_amount: 0,
                ehash_to_sat_ratio: 0.0,
                allowed: false,
                reason: Some("Keyset not in Melting state".to_string()),
            };
            (StatusCode::OK, Json(preview)).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}
