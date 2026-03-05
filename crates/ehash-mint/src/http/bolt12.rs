//! BOLT12 offer endpoint for the ehash mint.
//!
//! This module provides the endpoint for discovering the mint's BOLT12 offer
//! that anyone can pay to fund miner payouts.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::ldk::Bolt12State;

/// Response for the BOLT12 offer endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bolt12OfferResponse {
    /// The BOLT12 offer string (lno1...)
    pub offer: String,
}

/// Error response when BOLT12 is not available.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bolt12ErrorResponse {
    pub error: String,
    pub code: u16,
}

/// Handler for GET /v1/info/bolt12-offer
///
/// Returns the mint's BOLT12 offer for funding miner payouts.
/// Any payment to this offer will trigger keyset rotation and enable
/// immediate melting at the calculated ehash:sat ratio.
pub async fn get_bolt12_offer(
    State(state): State<Bolt12State>,
) -> Result<Json<Bolt12OfferResponse>, (StatusCode, Json<Bolt12ErrorResponse>)> {
    match state.get_offer().await {
        Some(offer) => Ok(Json(Bolt12OfferResponse { offer })),
        None => Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(Bolt12ErrorResponse {
                error: "BOLT12 not available - Lightning node not configured or not ready".to_string(),
                code: 503,
            }),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_bolt12_not_available() {
        let state = Bolt12State::new();
        let result = get_bolt12_offer(State(state)).await;
        assert!(result.is_err());
        let (status, _) = result.unwrap_err();
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn test_bolt12_available() {
        use crate::ldk::Bolt12OfferInfo;
        
        let state = Bolt12State::new();
        state.set_offer(Bolt12OfferInfo {
            offer: "lno1test...".to_string(),
            offer_id: "test-id".to_string(),
        }).await;
        
        let result = get_bolt12_offer(State(state)).await;
        assert!(result.is_ok());
        let response = result.unwrap();
        assert_eq!(response.offer, "lno1test...");
    }
}
