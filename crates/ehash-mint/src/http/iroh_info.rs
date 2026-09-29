//! Iroh connectivity info + operator pairing endpoints.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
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
///
/// It also holds the SHA-256 of the operator secret (`[iroh]
/// pair_token_secret`). The route is only mounted when that secret is
/// configured, and every request must present it as a bearer token.
#[derive(Clone)]
pub struct IrohPairingState {
    admission: Arc<Mutex<AdmissionPolicy>>,
    node_id: IrohInfoState,
    secret_hash: [u8; 32],
}

impl IrohPairingState {
    pub fn new(
        admission: Arc<Mutex<AdmissionPolicy>>,
        node_id: IrohInfoState,
        operator_secret: &str,
    ) -> Self {
        Self {
            admission,
            node_id,
            secret_hash: Sha256::digest(operator_secret.as_bytes()).into(),
        }
    }

    /// Constant-time check of the `Authorization: Bearer <secret>` header.
    ///
    /// Both sides are hashed first so the comparison runs over equal-length
    /// digests and leaks neither content nor length of the secret.
    fn is_authorized(&self, headers: &HeaderMap) -> bool {
        let Some(presented) = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(bearer_token)
        else {
            return false;
        };
        let presented: [u8; 32] = Sha256::digest(presented.as_bytes()).into();
        presented.ct_eq(&self.secret_hash).into()
    }
}

/// Extract the credential from a `Bearer <token>` header value (the scheme is
/// case-insensitive).
fn bearer_token(value: &str) -> Option<&str> {
    let (scheme, token) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = token.trim();
    (!token.is_empty()).then_some(token)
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
/// add itself to the allowlist, which admits it to every Iroh RPC and to
/// SV2-over-Iroh share submission.
///
/// Requires `Authorization: Bearer <[iroh] pair_token_secret>`; anything else
/// gets 401. The route is not mounted at all when no secret is configured. At
/// most [`ehash_iroh::admission::MAX_PENDING_PAIR_TOKENS`] tokens are
/// outstanding at once; older ones are evicted.
pub async fn post_iroh_pair_token(
    State(state): State<IrohPairingState>,
    headers: HeaderMap,
) -> Response {
    if !state.is_authorized(&headers) {
        tracing::warn!("Rejected Iroh pair-token request without a valid operator secret");
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
        )
            .into_response();
    }

    let pair_token = state.admission.lock().await.generate_pair_token();
    let node_id = state.node_id.get().await.map(|info| info.node_id);
    let pairing_uri = node_id
        .as_ref()
        .map(|id| crate::mobile::qr::build_pairing_uri(id, &pair_token));

    tracing::info!("Operator minted a new Iroh pair token");
    Json(PairTokenResponse {
        pair_token,
        node_id,
        pairing_uri,
    })
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use axum::routing::post;
    use axum::Router;
    use ehash_iroh::admission::AdmissionMode;
    use tower::ServiceExt;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    fn app() -> (Router, Arc<Mutex<AdmissionPolicy>>) {
        let admission = Arc::new(Mutex::new(AdmissionPolicy::new(
            AdmissionMode::PairThenAllowlist,
            vec![],
        )));
        let state = IrohPairingState::new(Arc::clone(&admission), IrohInfoState::new(), SECRET);
        let router = Router::new()
            .route("/v1/iroh/pair-token", post(post_iroh_pair_token))
            .with_state(state);
        (router, admission)
    }

    async fn post_with(auth: Option<&str>) -> (StatusCode, Vec<u8>) {
        let (router, _) = app();
        let mut req = Request::post("/v1/iroh/pair-token");
        if let Some(auth) = auth {
            req = req.header(header::AUTHORIZATION, auth);
        }
        let resp = router
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        (status, body)
    }

    #[tokio::test]
    async fn rejects_missing_or_wrong_secret() {
        for auth in [
            None,
            Some("Bearer wrong"),
            Some(SECRET),
            Some("Basic 0123456789abcdef0123456789abcdef"),
            Some("Bearer "),
        ] {
            let (status, _) = post_with(auth).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "auth={auth:?}");
        }
    }

    #[tokio::test]
    async fn issues_a_token_that_the_admission_policy_accepts() {
        let (router, admission) = app();
        let req = Request::post("/v1/iroh/pair-token")
            .header(header::AUTHORIZATION, format!("bearer {SECRET}"))
            .body(Body::empty())
            .unwrap();
        let resp = router.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let parsed: PairTokenResponse = serde_json::from_slice(&body).unwrap();
        assert_eq!(parsed.pair_token.len(), 64);
        assert!(admission
            .lock()
            .await
            .validate_pair_token(&parsed.pair_token, "new_peer"));
    }

    #[test]
    fn bearer_token_parsing() {
        assert_eq!(bearer_token("Bearer abc"), Some("abc"));
        assert_eq!(bearer_token("BEARER  abc "), Some("abc"));
        assert_eq!(bearer_token("Bearer"), None);
        assert_eq!(bearer_token("Token abc"), None);
    }
}
