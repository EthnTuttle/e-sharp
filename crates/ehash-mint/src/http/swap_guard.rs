//! Swap guard for `POST /v1/swap`.
//!
//! Swap inputs must be on the lifecycle-Active keyset of their unit; see
//! [`crate::mint::cohort_signatory::check_swap_inputs`]. CDK serves the swap
//! route itself, so the guard is a layer that buffers the JSON body, checks
//! the input keysets and hands the body on unchanged.

use crate::keyset::KeysetStore;
use crate::mint::cohort_signatory::check_swap_inputs;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use std::sync::Arc;
use tracing::info;

/// The only path guarded. CDK's swap route is literal (no path parameter),
/// so no other spelling reaches the swap handler.
pub const SWAP_PATH: &str = "/v1/swap";

/// Largest swap body the guard buffers.
pub const SWAP_BODY_LIMIT: usize = 64 * 1024;

/// Refuse a swap whose inputs are not all on Active keysets.
///
/// A body that does not parse as a swap request is passed through, so CDK
/// answers it with its own error.
pub async fn guard_swap(
    State(store): State<Arc<KeysetStore>>,
    request: Request,
    next: Next,
) -> Response {
    if request.method() != Method::POST || request.uri().path() != SWAP_PATH {
        return next.run(request).await;
    }

    let (parts, body) = request.into_parts();
    let bytes = match axum::body::to_bytes(body, SWAP_BODY_LIMIT).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(serde_json::json!({
                    "code": 0,
                    "detail": format!("swap request larger than {SWAP_BODY_LIMIT} bytes"),
                })),
            )
                .into_response();
        }
    };

    if let Ok(swap) = serde_json::from_slice::<cdk_common::nuts::SwapRequest>(&bytes) {
        let ids = swap.inputs().iter().map(|p| &p.keyset_id);
        if let Err(e) = check_swap_inputs(&store, ids).await {
            info!(keyset_id = %e.keyset_id, "Swap refused: input keyset not Active");
            return (StatusCode::BAD_REQUEST, Json(e.to_json())).into_response();
        }
    }

    next.run(Request::from_parts(parts, Body::from(bytes)))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyset::KeysetLifecycle;
    use axum::routing::post;
    use axum::Router;
    use tower::ServiceExt;

    const ACTIVE: &str = "00a1b2c3d4e5f607";
    const MELTING: &str = "00c1b2c3d4e5f607";

    fn proof(keyset_id: &str) -> serde_json::Value {
        serde_json::json!({
            "amount": 1,
            "id": keyset_id,
            "secret": "407915bc212be61a77e3e6d2aeb4c727980bda51cd06a6afc29e2861768a7837",
            "C": "02bc9097997d81afb2cc7346b5e4345a9346bd2a506eb7958598a72f0cf85163ea",
        })
    }

    async fn app() -> Router {
        let store = Arc::new(KeysetStore::new_in_memory());
        store
            .upsert(KeysetLifecycle::new_active(ACTIVE.to_string(), 0))
            .await
            .unwrap();
        let mut lc = KeysetLifecycle::new_active(MELTING.to_string(), 0);
        lc.transition_to_calculating_ln([2; 32], 100).unwrap();
        lc.transition_to_melting(0.5, 50, 100, 1, vec![], 0)
            .unwrap();
        store.upsert(lc).await.unwrap();

        // Stand-in for CDK's swap handler: echoes the body it received.
        let inner = Router::new()
            .route(SWAP_PATH, post(|body: String| async move { body }))
            .route("/v1/melt", post(|| async { "melt" }));
        inner.layer(axum::middleware::from_fn_with_state(store, guard_swap))
    }

    async fn call(app: Router, path: &str, body: String) -> (StatusCode, String) {
        let request = Request::builder()
            .method(Method::POST)
            .uri(path)
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap();
        let response = app.oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    fn swap_body(inputs: &[&str]) -> String {
        serde_json::json!({
            "inputs": inputs.iter().map(|id| proof(id)).collect::<Vec<_>>(),
            "outputs": [],
        })
        .to_string()
    }

    #[tokio::test]
    async fn active_inputs_pass_through_unchanged() {
        let body = swap_body(&[ACTIVE]);
        let (status, echoed) = call(app().await, SWAP_PATH, body.clone()).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(echoed, body, "the body reaches the handler unchanged");
    }

    #[tokio::test]
    async fn non_active_input_is_refused_with_12002() {
        let (status, body) = call(app().await, SWAP_PATH, swap_body(&[ACTIVE, MELTING])).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["code"], 12002);
        assert_eq!(body["detail"], "keyset inactive: melt or send exact");
    }

    #[tokio::test]
    async fn other_paths_and_unparseable_bodies_are_not_guarded() {
        let (status, _) = call(app().await, "/v1/melt", swap_body(&[MELTING])).await;
        assert_eq!(status, StatusCode::OK);
        let (status, echoed) = call(app().await, SWAP_PATH, "not json".to_string()).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(echoed, "not json");
    }

    #[tokio::test]
    async fn oversized_body_is_refused() {
        let body = "x".repeat(SWAP_BODY_LIMIT + 1);
        let (status, _) = call(app().await, SWAP_PATH, body).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    }
}
