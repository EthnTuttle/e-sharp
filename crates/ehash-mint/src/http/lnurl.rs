//! LNURL-pay (Lightning Address) endpoint for the ehash mint.
//!
//! Implements LUD-06 (payRequest), LUD-09 (successAction), LUD-11 (verify),
//! and LUD-16 (Lightning Address / well-known). This allows the mint to receive
//! Lightning payments at mint@ln.virginiafreedom.tech via any LNURL-compatible wallet.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::RwLock;
use tracing::{info, warn};

use cdk_ldk_node::CdkLdkNode;
use ldk_node::lightning::ln::channelmanager::PaymentId;
use ldk_node::lightning_invoice::Bolt11InvoiceDescription;
use ldk_node::payment::{PaymentKind, PaymentStatus};

// ─── LNURL-pay JSON types (LUD-06) ──────────────────────────────────────────

/// LUD-06 first-call response (payRequest tag).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LnurlPayResponse {
    /// URL the wallet will call with ?amount=<msat>
    pub callback: String,
    /// Maximum sendable amount in millisatoshis.
    pub max_sendable: u64,
    /// Minimum sendable amount in millisatoshis.
    pub min_sendable: u64,
    /// JSON-encoded metadata array (used to derive description_hash for the invoice).
    pub metadata: String,
    /// Must be "payRequest".
    pub tag: String,
    /// Maximum comment length allowed (0 = no comments).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment_allowed: Option<u64>,
}

/// LUD-06 callback response containing the BOLT11 invoice.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LnurlCallbackResponse {
    /// BOLT11 payment request string.
    pub pr: String,
    /// Route hints (empty for standard use).
    pub routes: Vec<serde_json::Value>,
    /// Action to display on success (LUD-09).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success_action: Option<SuccessAction>,
    /// Verify URL for checking payment status (LUD-11).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify: Option<String>,
}

/// LUD-09 success action (message type).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuccessAction {
    pub tag: String,
    pub message: String,
}

/// LUD-11 verify response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyResponse {
    /// Whether the payment has been settled.
    pub settled: bool,
    /// Hex-encoded preimage if the payment is settled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preimage: Option<String>,
}

/// LNURL error response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LnurlErrorResponse {
    pub status: String,
    pub reason: String,
}

impl LnurlErrorResponse {
    fn new(reason: impl Into<String>) -> Self {
        Self {
            status: "ERROR".to_string(),
            reason: reason.into(),
        }
    }
}

// ─── State ───────────────────────────────────────────────────────────────────

/// Metadata about a generated invoice for tracking.
#[derive(Debug, Clone)]
pub struct InvoiceMeta {
    /// When the invoice was created (unix secs).
    pub created_at: u64,
    /// Amount in msats.
    pub amount_msat: u64,
    /// Optional comment from the payer.
    pub comment: Option<String>,
}

/// Shared state for LNURL-pay endpoints.
#[derive(Debug, Clone)]
pub struct LnurlState {
    /// The LDK node for generating invoices and checking payment status.
    pub ldk_node: Arc<CdkLdkNode>,
    /// Domain name (e.g. "ln.virginiafreedom.tech").
    pub domain: String,
    /// Username part of the Lightning Address (e.g. "mint").
    pub name: String,
    /// Minimum sendable in millisatoshis.
    pub min_sendable: u64,
    /// Maximum sendable in millisatoshis.
    pub max_sendable: u64,
    /// Maximum comment length (0 = disabled).
    pub comment_allowed: u64,
    /// Track invoices we've issued (payment_hash_hex -> meta).
    pub invoices: Arc<RwLock<HashMap<String, InvoiceMeta>>>,
}

// ─── Handlers ────────────────────────────────────────────────────────────────

/// GET /.well-known/lnurlp/{name}
///
/// LUD-16 Lightning Address discovery endpoint.
/// Returns the LNURL-pay metadata so wallets know how to pay this address.
pub async fn get_lnurlp_wellknown(
    State(state): State<LnurlState>,
    Path(name): Path<String>,
) -> Result<Json<LnurlPayResponse>, (StatusCode, Json<LnurlErrorResponse>)> {
    if name != state.name {
        return Err((
            StatusCode::NOT_FOUND,
            Json(LnurlErrorResponse::new(format!(
                "User '{}' not found",
                name
            ))),
        ));
    }

    let metadata = build_metadata(&state.name, &state.domain);
    let callback = format!("https://{}/lnurlp/callback/{}", state.domain, state.name);

    Ok(Json(LnurlPayResponse {
        callback,
        max_sendable: state.max_sendable,
        min_sendable: state.min_sendable,
        metadata,
        tag: "payRequest".to_string(),
        comment_allowed: if state.comment_allowed > 0 {
            Some(state.comment_allowed)
        } else {
            None
        },
    }))
}

/// Query parameters for the callback endpoint.
#[derive(Debug, Deserialize)]
pub struct CallbackParams {
    /// Amount in millisatoshis.
    pub amount: u64,
    /// Optional payer comment.
    pub comment: Option<String>,
}

/// GET /lnurlp/callback/{name}?amount=<msat>&comment=<optional>
///
/// LUD-06 callback: generates a BOLT11 invoice for the requested amount.
pub async fn get_lnurlp_callback(
    State(state): State<LnurlState>,
    Path(name): Path<String>,
    Query(params): Query<CallbackParams>,
) -> Result<Json<LnurlCallbackResponse>, (StatusCode, Json<LnurlErrorResponse>)> {
    if name != state.name {
        return Err((
            StatusCode::NOT_FOUND,
            Json(LnurlErrorResponse::new(format!(
                "User '{}' not found",
                name
            ))),
        ));
    }

    let amount_msat = params.amount;

    // Validate amount
    if amount_msat < state.min_sendable {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(LnurlErrorResponse::new(format!(
                "Amount {}msat is below minimum {}msat",
                amount_msat, state.min_sendable
            ))),
        ));
    }
    if amount_msat > state.max_sendable {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(LnurlErrorResponse::new(format!(
                "Amount {}msat exceeds maximum {}msat",
                amount_msat, state.max_sendable
            ))),
        ));
    }

    // Build metadata and hash it for the invoice description_hash
    let metadata = build_metadata(&state.name, &state.domain);
    let metadata_hash = Sha256::digest(metadata.as_bytes());

    // Create BOLT11 invoice via LDK node.
    // Use Direct description with the metadata string since description_hash
    // requires the Sha256 wrapper from lightning_invoice which needs specific construction.
    // For LNURL-pay spec compliance we should use description_hash, but the LDK
    // Bolt11InvoiceDescription::Hash path requires lightning_invoice::Sha256 which wraps
    // bitcoin::hashes::sha256::Hash. We construct it properly.
    let description = {
        use ldk_node::bitcoin::hashes::Hash;
        let hash_bytes: [u8; 32] = metadata_hash.into();
        let btc_hash = ldk_node::bitcoin::hashes::sha256::Hash::from_byte_array(hash_bytes);
        let ln_sha256 = ldk_node::lightning_invoice::Sha256(btc_hash);
        Bolt11InvoiceDescription::Hash(ln_sha256)
    };

    let node = state.ldk_node.node();
    let invoice = node
        .bolt11_payment()
        .receive(amount_msat, &description, 3600)
        .map_err(|e| {
            warn!(error = %e, "Failed to create BOLT11 invoice for LNURL-pay");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(LnurlErrorResponse::new(format!(
                    "Invoice creation failed: {}",
                    e
                ))),
            )
        })?;

    // payment_hash() returns &sha256::Hash; use to_byte_array (requires copy) for hex encoding
    let payment_hash_hex = {
        use ldk_node::bitcoin::hashes::Hash;
        hex::encode(invoice.payment_hash().to_byte_array())
    };
    let invoice_str = invoice.to_string();

    info!(
        payment_hash = %payment_hash_hex,
        amount_msat = amount_msat,
        "LNURL-pay invoice created"
    );

    // Store invoice metadata for verify endpoint
    let meta = InvoiceMeta {
        created_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        amount_msat,
        comment: params.comment,
    };
    state
        .invoices
        .write()
        .await
        .insert(payment_hash_hex.clone(), meta);

    let verify_url = format!(
        "https://{}/lnurlp/verify/{}/{}",
        state.domain, state.name, payment_hash_hex
    );

    Ok(Json(LnurlCallbackResponse {
        pr: invoice_str,
        routes: vec![],
        success_action: Some(SuccessAction {
            tag: "message".to_string(),
            message: "Payment received - thank you for funding ehash miner payouts!".to_string(),
        }),
        verify: Some(verify_url),
    }))
}

/// GET /lnurlp/verify/{name}/{payment_hash}
///
/// LUD-11 payment verification endpoint.
pub async fn get_lnurlp_verify(
    State(state): State<LnurlState>,
    Path((name, payment_hash)): Path<(String, String)>,
) -> Result<Json<VerifyResponse>, (StatusCode, Json<LnurlErrorResponse>)> {
    if name != state.name {
        return Err((
            StatusCode::NOT_FOUND,
            Json(LnurlErrorResponse::new(format!(
                "User '{}' not found",
                name
            ))),
        ));
    }

    // Check if we know about this payment hash
    let known = state.invoices.read().await.contains_key(&payment_hash);
    if !known {
        return Err((
            StatusCode::NOT_FOUND,
            Json(LnurlErrorResponse::new("Unknown payment hash")),
        ));
    }

    // Look up payment status in the LDK node
    let hash_bytes = hex::decode(&payment_hash).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(LnurlErrorResponse::new("Invalid payment hash hex")),
        )
    })?;

    if hash_bytes.len() != 32 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(LnurlErrorResponse::new(
                "Payment hash must be 32 bytes",
            )),
        ));
    }

    let mut id_bytes = [0u8; 32];
    id_bytes.copy_from_slice(&hash_bytes);
    let payment_id = PaymentId(id_bytes);

    let node = state.ldk_node.node();
    let payment = node.payment(&payment_id);

    match payment {
        Some(details) if details.status == PaymentStatus::Succeeded => {
            // Extract preimage from the payment kind
            let preimage = match &details.kind {
                PaymentKind::Bolt11 { preimage, .. } => preimage.as_ref().map(|p| hex::encode(p.0)),
                PaymentKind::Bolt11Jit { preimage, .. } => {
                    preimage.as_ref().map(|p| hex::encode(p.0))
                }
                _ => None,
            };
            Ok(Json(VerifyResponse {
                settled: true,
                preimage,
            }))
        }
        _ => Ok(Json(VerifyResponse {
            settled: false,
            preimage: None,
        })),
    }
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

/// Build the LUD-06 metadata JSON string.
///
/// This is a JSON array of [mime-type, content] pairs used both for display
/// and for computing the invoice description_hash.
fn build_metadata(name: &str, domain: &str) -> String {
    serde_json::json!([
        ["text/identifier", format!("{}@{}", name, domain)],
        ["text/plain", "ehash mint - fund miner payouts"]
    ])
    .to_string()
}
