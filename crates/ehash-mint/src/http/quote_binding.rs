//! Quote-to-keyset binding for ehash mint requests.
//!
//! Each ehash quote is bound to the keyset its issuance was credited to (the
//! quote's `extra_json.keyset_id`). CDK signs outputs on any active keyset, so
//! without this check a miner could credit issuance to a low-weight tranche
//! and mint the tokens on a high-weight one, or on a keyset that never
//! recorded the issuance and whose payout would then ignore it.
//!
//! The guard runs before CDK on `POST /v1/mint/ehash` and
//! `POST /v1/mint/ehash/batch`, and [`check_quote_binding`] is shared with the
//! iroh RPC mint methods.

use crate::mint::quote::bound_keyset_id;
use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use cdk::mint::{Mint, QuoteId};
use std::str::FromStr;
use std::sync::Arc;
use tracing::warn;

/// Cashu error code for "keyset inactive": the outputs name a keyset the quote
/// may not be minted on.
pub const KEYSET_NOT_BOUND_CODE: u16 = 12002;

/// Largest mint request body the guard buffers (axum's default body limit).
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// Verify that every output is on the keyset each quote is bound to.
///
/// Quotes that cannot be found, or that carry no binding (created before
/// binding existed), are left to CDK. Returns the rejection detail on mismatch.
pub async fn check_quote_binding(
    mint: &Mint,
    quote_ids: &[QuoteId],
    output_keyset_ids: &[String],
) -> Result<(), String> {
    for quote_id in quote_ids {
        let quote = match mint.localstore().get_mint_quote(quote_id).await {
            Ok(Some(quote)) => quote,
            Ok(None) => continue,
            Err(e) => return Err(format!("failed to load quote {quote_id}: {e}")),
        };
        let Some(bound) = bound_keyset_id(&quote) else {
            continue;
        };
        if let Some(other) = output_keyset_ids.iter().find(|id| **id != bound) {
            return Err(format!(
                "quote {quote_id} must be minted on keyset {bound}, not {other}"
            ));
        }
    }
    Ok(())
}

/// Extract the quote ids and output keyset ids from a single or batch mint
/// request body. `None` if the body is not a recognisable mint request.
fn parse_mint_body(body: &[u8]) -> Option<(Vec<QuoteId>, Vec<String>)> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let quote_values: Vec<&serde_json::Value> = match (value.get("quote"), value.get("quotes")) {
        (Some(q), _) => vec![q],
        (None, Some(serde_json::Value::Array(qs))) => qs.iter().collect(),
        _ => return None,
    };
    let quote_ids = quote_values
        .into_iter()
        .map(|q| q.as_str().and_then(|s| QuoteId::from_str(s).ok()))
        .collect::<Option<Vec<_>>>()?;
    let output_ids = value
        .get("outputs")?
        .as_array()?
        .iter()
        .map(|o| o.get("id").and_then(|id| id.as_str()).map(str::to_string))
        .collect::<Option<Vec<_>>>()?;
    Some((quote_ids, output_ids))
}

fn is_guarded(method: &Method, path: &str) -> bool {
    method == Method::POST && matches!(path, "/v1/mint/ehash" | "/v1/mint/ehash/batch")
}

/// Axum middleware rejecting ehash mint requests whose outputs are not on the
/// quote's bound keyset. Other requests pass through untouched.
pub async fn guard(State(mint): State<Arc<Mint>>, request: Request, next: Next) -> Response {
    if !is_guarded(request.method(), request.uri().path()) {
        return next.run(request).await;
    }

    let (parts, body) = request.into_parts();
    let bytes = match to_bytes(body, MAX_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(e) => {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(
                    serde_json::json!({"detail": format!("invalid request body: {e}"), "code": 0}),
                ),
            )
                .into_response();
        }
    };

    if let Some((quote_ids, output_ids)) = parse_mint_body(&bytes) {
        if let Err(detail) = check_quote_binding(&mint, &quote_ids, &output_ids).await {
            warn!(%detail, "Rejected mint request on a keyset the quote is not bound to");
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": detail, "code": KEYSET_NOT_BOUND_CODE})),
            )
                .into_response();
        }
    }

    next.run(Request::from_parts(parts, Body::from(bytes)))
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MintConfig;
    use crate::mint::cdk_mint::EhashCdkMint;
    use crate::mint::epoch::EpochFlush;
    use axum::routing::post;
    use axum::Router;
    use tower::ServiceExt;

    fn test_config() -> MintConfig {
        MintConfig {
            listen_host: "127.0.0.1".to_string(),
            listen_port: 8092,
            name: "Test".to_string(),
            description: "Test mint".to_string(),
            base_reward: 100,
            block_bonus_multiplier: 100,
            quote_expiry_secs: 86400,
            mint_seed: None,
        }
    }

    async fn test_mint() -> (EhashCdkMint, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "ehash-quote-binding-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mint = EhashCdkMint::new(test_config(), dir.join("test.db"), [9u8; 32])
            .await
            .unwrap();
        (mint, dir)
    }

    async fn create_quote(mint: &EhashCdkMint, keyset_id: Option<String>, hash: u8) -> String {
        let pubkey =
            hex::decode("0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798")
                .unwrap();
        let quotes = mint
            .batch_create_quotes(vec![EpochFlush {
                pubkey_hex: hex::encode(&pubkey),
                pubkey,
                total_amount: 8,
                share_hashes: vec![hex::encode([hash; 32])],
                block_found: false,
                tranche_amounts: vec![(1, 8)],
                keyset_id,
            }])
            .await
            .unwrap();
        quotes[0].id.to_string()
    }

    fn mint_body(quote: &str, keyset_id: &str) -> String {
        serde_json::json!({
            "quote": quote,
            "outputs": [{
                "amount": 8,
                "id": keyset_id,
                "B_": "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798",
            }],
        })
        .to_string()
    }

    /// Router whose downstream handler records that the request got through.
    fn guarded_router(mint: Arc<Mint>) -> Router {
        Router::new()
            .route("/v1/mint/ehash", post(|body: String| async move { body }))
            .route(
                "/v1/mint/ehash/batch",
                post(|body: String| async move { body }),
            )
            .layer(axum::middleware::from_fn_with_state(mint, guard))
    }

    async fn send(router: Router, path: &str, body: String) -> (StatusCode, serde_json::Value) {
        let response = router
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(path)
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), MAX_BODY_BYTES)
            .await
            .unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    #[tokio::test]
    async fn test_guard_rejects_outputs_on_other_keyset() {
        let (mint, dir) = test_mint().await;
        let bound = "00aaaaaaaaaaaaaa".to_string();
        let other = "00bbbbbbbbbbbbbb";
        let quote = create_quote(&mint, Some(bound.clone()), 1).await;
        let router = guarded_router(Arc::clone(mint.mint()));

        let (status, body) = send(router.clone(), "/v1/mint/ehash", mint_body(&quote, other)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], KEYSET_NOT_BOUND_CODE);

        // The batch endpoint is guarded too.
        let batch = serde_json::json!({
            "quotes": [quote],
            "outputs": [{"amount": 8, "id": other, "B_": "02"}],
        })
        .to_string();
        let (status, body) = send(router.clone(), "/v1/mint/ehash/batch", batch).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], KEYSET_NOT_BOUND_CODE);

        // Outputs on the bound keyset pass through to CDK unchanged.
        let request = mint_body(&quote, &bound);
        let (status, body) = send(router, "/v1/mint/ehash", request.clone()).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            serde_json::from_str::<serde_json::Value>(&request).unwrap()
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn test_guard_passes_unbound_quotes_and_other_routes() {
        let (mint, dir) = test_mint().await;
        let quote = create_quote(&mint, None, 2).await;
        let router = guarded_router(Arc::clone(mint.mint()));

        let (status, _) = send(
            router.clone(),
            "/v1/mint/ehash",
            mint_body(&quote, "00bbbbbbbbbbbbbb"),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "unbound quotes are left to CDK");

        // Malformed bodies are left to CDK to reject.
        let (status, _) = send(router, "/v1/mint/ehash", "not json".to_string()).await;
        assert_eq!(status, StatusCode::OK);

        assert!(!is_guarded(&Method::POST, "/v1/swap"));
        assert!(!is_guarded(&Method::GET, "/v1/mint/ehash"));

        let _ = std::fs::remove_dir_all(dir);
    }
}
