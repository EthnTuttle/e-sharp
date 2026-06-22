//! LNURL management HTTP endpoints.
//!
//! Provides REST API for monitoring LNURL-pay status and invoices
//! through the management interface.

use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use ldk_node::lightning::ln::channelmanager::PaymentId;
use ldk_node::payment::PaymentStatus;
use serde::{Deserialize, Serialize};

use super::lnurl::LnurlState;

// ─── Request/Response types ──────────────────────────────────────────────────

/// Response containing LNURL-pay service status.
#[derive(Debug, Clone, Serialize)]
pub struct LnurlStatusResponse {
    pub enabled: bool,
    pub lightning_address: String,
    pub domain: String,
    pub min_sendable_msat: u64,
    pub max_sendable_msat: u64,
    pub invoices_issued: u32,
    pub invoices_paid: u32,
}

/// Query parameters for the invoices list endpoint.
#[derive(Debug, Deserialize)]
pub struct InvoicesQuery {
    /// Maximum number of invoices to return.
    #[serde(default = "default_limit")]
    pub limit: u32,
}

fn default_limit() -> u32 {
    50
}

/// Response containing a list of LNURL invoices.
#[derive(Debug, Clone, Serialize)]
pub struct LnurlInvoicesResponse {
    pub invoices: Vec<LnurlInvoiceEntry>,
}

/// A single LNURL invoice entry.
#[derive(Debug, Clone, Serialize)]
pub struct LnurlInvoiceEntry {
    pub payment_hash: String,
    pub amount_msat: u64,
    pub created_at: u64,
    pub comment: Option<String>,
    pub settled: bool,
}

// ─── Handlers ────────────────────────────────────────────────────────────────

/// GET /v1/lnurl/status
///
/// Returns LNURL-pay service status and configuration.
pub async fn get_lnurl_status(
    State(state): State<LnurlState>,
) -> Json<LnurlStatusResponse> {
    let invoices = state.invoices.read().await;
    let invoices_issued = invoices.len() as u32;

    // Check how many invoices have been paid by looking up payment status
    let node = state.ldk_node.node();
    let mut invoices_paid: u32 = 0;
    for payment_hash_hex in invoices.keys() {
        if let Ok(hash_bytes) = hex::decode(payment_hash_hex) {
            if hash_bytes.len() == 32 {
                let mut id_bytes = [0u8; 32];
                id_bytes.copy_from_slice(&hash_bytes);
                let payment_id = PaymentId(id_bytes);
                if let Some(details) = node.payment(&payment_id) {
                    if details.status == PaymentStatus::Succeeded {
                        invoices_paid += 1;
                    }
                }
            }
        }
    }

    let lightning_address = format!("{}@{}", state.name, state.domain);

    Json(LnurlStatusResponse {
        enabled: true,
        lightning_address,
        domain: state.domain.clone(),
        min_sendable_msat: state.min_sendable,
        max_sendable_msat: state.max_sendable,
        invoices_issued,
        invoices_paid,
    })
}

/// GET /v1/lnurl/invoices
///
/// Returns recent LNURL-pay invoices with their settlement status.
pub async fn get_lnurl_invoices(
    State(state): State<LnurlState>,
    Query(params): Query<InvoicesQuery>,
) -> Json<LnurlInvoicesResponse> {
    let invoices_map = state.invoices.read().await;
    let node = state.ldk_node.node();
    let limit = params.limit.max(1).min(500) as usize;

    // Collect all invoices with their metadata, sorted by creation time (newest first)
    let mut entries: Vec<LnurlInvoiceEntry> = invoices_map
        .iter()
        .map(|(payment_hash_hex, meta)| {
            // Check settlement status
            let settled = if let Ok(hash_bytes) = hex::decode(payment_hash_hex) {
                if hash_bytes.len() == 32 {
                    let mut id_bytes = [0u8; 32];
                    id_bytes.copy_from_slice(&hash_bytes);
                    let payment_id = PaymentId(id_bytes);
                    node.payment(&payment_id)
                        .map(|d| d.status == PaymentStatus::Succeeded)
                        .unwrap_or(false)
                } else {
                    false
                }
            } else {
                false
            };

            LnurlInvoiceEntry {
                payment_hash: payment_hash_hex.clone(),
                amount_msat: meta.amount_msat,
                created_at: meta.created_at,
                comment: meta.comment.clone(),
                settled,
            }
        })
        .collect();

    // Sort by created_at descending (newest first)
    entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    entries.truncate(limit);

    Json(LnurlInvoicesResponse { invoices: entries })
}

// ─── Router ──────────────────────────────────────────────────────────────────

/// Create the LNURL management router mounted under /v1/lnurl/.
pub fn lnurl_management_routes(state: LnurlState) -> Router {
    Router::new()
        .route("/v1/lnurl/status", get(get_lnurl_status))
        .route("/v1/lnurl/invoices", get(get_lnurl_invoices))
        .with_state(state)
}
