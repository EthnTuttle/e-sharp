//! NUT-28: Quote lookup by public key
//!
//! This module implements the NUT-28 endpoint for querying mint quotes
//! by the miner's public key, with BIP340 Schnorr signature verification.
//!
//! ## Endpoint
//!
//! `POST /v1/mint/quote/{method}/pubkey`
//!
//! ## Request Body
//!
//! ```json
//! {
//!   "pubkey": "<hex-encoded 33-byte compressed secp256k1 pubkey>",
//!   "timestamp": <unix_timestamp>,
//!   "signature": "<BIP340 Schnorr signature, hex>",
//!   "unit": "<optional unit filter>",
//!   "state": "<optional state filter>"
//! }
//! ```
//!
//! ## Signature Message
//!
//! `SHA256("quote_lookup" || pubkey || timestamp || unit || state)`
//!
//! Where `||` is concatenation and null fields use empty string.

use super::AppState;
use crate::mint::{QuoteRecord, QuoteStatus};

use axum::{extract::State, http::StatusCode, Json};
use bitcoin::secp256k1::{self, Message, Secp256k1};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tracing::{debug, warn};

/// Error code for invalid signature (NUT-28 spec).
pub const INVALID_SIGNATURE_ERROR_CODE: u32 = 20010;

/// Maximum allowed timestamp skew in seconds (5 minutes).
const MAX_TIMESTAMP_SKEW_SECS: u64 = 300;

/// Request body for POST /v1/mint/quote/{method}/pubkey
#[derive(Debug, Clone, Deserialize)]
pub struct PostMintQuotesByPubkeyRequest {
    /// Hex-encoded 33-byte compressed secp256k1 public key
    pub pubkey: String,

    /// Unix timestamp when the request was signed
    pub timestamp: u64,

    /// BIP340 Schnorr signature (hex-encoded, 64 bytes)
    pub signature: String,

    /// Optional unit filter (e.g., "ehash")
    #[serde(default)]
    pub unit: Option<String>,

    /// Optional state filter (e.g., "PAID", "PENDING", "ISSUED")
    #[serde(default)]
    pub state: Option<String>,
}

/// Response body for POST /v1/mint/quote/{method}/pubkey
#[derive(Debug, Clone, Serialize)]
pub struct PostMintQuotesByPubkeyResponse {
    /// Array of matching mint quotes
    pub quotes: Vec<MintQuoteResponse>,
}

/// Individual mint quote in the response (Cashu MintQuoteResponse format).
#[derive(Debug, Clone, Serialize)]
pub struct MintQuoteResponse {
    /// Quote ID
    pub quote: String,

    /// Request identifier (share hash for ehash)
    pub request: String,

    /// Whether the quote has been paid
    pub paid: bool,

    /// Quote state: "UNPAID", "PAID", "PENDING", or "ISSUED"
    pub state: String,

    /// Unix timestamp when quote expires
    pub expiry: u64,

    /// Amount in the quote's unit
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<u64>,

    /// Unit of the quote
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// Error response for NUT-28 endpoint.
#[derive(Debug, Clone, Serialize)]
pub struct Nut28Error {
    /// Error code
    pub code: u32,

    /// Error detail message
    pub detail: String,
}

impl From<&QuoteRecord> for MintQuoteResponse {
    fn from(record: &QuoteRecord) -> Self {
        let state = match record.status {
            QuoteStatus::Paid => "PAID",
            QuoteStatus::Issued => "ISSUED",
            QuoteStatus::Unpaid => "UNPAID",
        };

        MintQuoteResponse {
            quote: record.quote_id.clone(),
            request: record.share_hash_hex.clone(),
            paid: matches!(record.status, QuoteStatus::Paid),
            state: state.to_string(),
            expiry: record.expires_at,
            amount: Some(record.amount),
            unit: Some(record.unit.clone()),
        }
    }
}

/// Whether a quote in `quote_unit` passes the request's unit filter.
///
/// The filter names one unit exactly (`ehash-t3`). The family name `ehash`,
/// which clients sent before per-tranche units existed, matches every ehash
/// unit (the legacy unit and all tranche units).
pub(crate) fn unit_filter_matches(filter: &str, quote_unit: &str) -> bool {
    let filter = filter.to_ascii_lowercase();
    filter == quote_unit
        || (filter == "ehash"
            && crate::mint::cdk_mint::is_ehash_unit(&cdk::nuts::CurrencyUnit::custom(quote_unit))
                .is_some())
}

/// POST /v1/mint/quote/ehash/pubkey - Query quotes by public key
///
/// This endpoint allows miners to query their quotes by providing their
/// public key along with a BIP340 Schnorr signature for authentication.
pub async fn post_mint_quotes_by_pubkey(
    State(state): State<AppState>,
    Json(request): Json<PostMintQuotesByPubkeyRequest>,
) -> Result<Json<PostMintQuotesByPubkeyResponse>, (StatusCode, Json<Nut28Error>)> {
    debug!(
        pubkey = %&request.pubkey[..16.min(request.pubkey.len())],
        timestamp = request.timestamp,
        "NUT-28 quote lookup request"
    );

    // Parse and validate the public key
    let pubkey_bytes = hex::decode(&request.pubkey).map_err(|e| {
        warn!(error = %e, "Invalid pubkey hex encoding");
        (
            StatusCode::BAD_REQUEST,
            Json(Nut28Error {
                code: INVALID_SIGNATURE_ERROR_CODE,
                detail: format!("Invalid pubkey hex: {}", e),
            }),
        )
    })?;

    if pubkey_bytes.len() != 33 {
        warn!(len = pubkey_bytes.len(), "Invalid pubkey length");
        return Err((
            StatusCode::BAD_REQUEST,
            Json(Nut28Error {
                code: INVALID_SIGNATURE_ERROR_CODE,
                detail: format!(
                    "Invalid pubkey length: expected 33 bytes, got {}",
                    pubkey_bytes.len()
                ),
            }),
        ));
    }

    // Validate timestamp (prevent replay attacks)
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let timestamp_diff = if request.timestamp > now {
        request.timestamp - now
    } else {
        now - request.timestamp
    };

    if timestamp_diff > MAX_TIMESTAMP_SKEW_SECS {
        warn!(
            timestamp = request.timestamp,
            now = now,
            diff = timestamp_diff,
            "Timestamp too far from current time"
        );
        return Err((
            StatusCode::BAD_REQUEST,
            Json(Nut28Error {
                code: INVALID_SIGNATURE_ERROR_CODE,
                detail: format!(
                    "Timestamp is {} seconds from current time, max allowed is {}",
                    timestamp_diff, MAX_TIMESTAMP_SKEW_SECS
                ),
            }),
        ));
    }

    // Parse signature
    let signature_bytes = hex::decode(&request.signature).map_err(|e| {
        warn!(error = %e, "Invalid signature hex encoding");
        (
            StatusCode::BAD_REQUEST,
            Json(Nut28Error {
                code: INVALID_SIGNATURE_ERROR_CODE,
                detail: format!("Invalid signature hex: {}", e),
            }),
        )
    })?;

    // Verify BIP340 Schnorr signature
    if !verify_quote_lookup_signature(
        &pubkey_bytes,
        request.timestamp,
        request.unit.as_deref(),
        request.state.as_deref(),
        &signature_bytes,
    ) {
        warn!(
            pubkey = %&request.pubkey[..16.min(request.pubkey.len())],
            "Signature verification failed"
        );
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(Nut28Error {
                code: INVALID_SIGNATURE_ERROR_CODE,
                detail: "Invalid signature".to_string(),
            }),
        ));
    }

    // Convert to fixed-size array for query
    let pubkey_array: [u8; 33] = pubkey_bytes.try_into().unwrap();

    // Query quotes from manager
    let quotes = state.quote_manager.get_quotes_by_pubkey(&pubkey_array).await;

    // Apply filters
    let filtered_quotes: Vec<MintQuoteResponse> = quotes
        .iter()
        .filter(|q| {
            // Filter by unit if specified
            if let Some(ref unit) = request.unit {
                if !unit_filter_matches(unit, &q.unit) {
                    return false;
                }
            }

            // Filter by state if specified
            if let Some(ref state_filter) = request.state {
                let quote_state = match q.status {
                    QuoteStatus::Paid => "PAID",
                    QuoteStatus::Issued => "ISSUED",
                    QuoteStatus::Unpaid => "UNPAID",
                };
                if quote_state != state_filter.to_uppercase() {
                    return false;
                }
            }

            true
        })
        .map(MintQuoteResponse::from)
        .collect();

    debug!(
        pubkey = %&request.pubkey[..16.min(request.pubkey.len())],
        count = filtered_quotes.len(),
        "Quote lookup successful"
    );

    Ok(Json(PostMintQuotesByPubkeyResponse {
        quotes: filtered_quotes,
    }))
}

/// Verify a BIP340 Schnorr signature for quote lookup.
///
/// The message format is: SHA256("quote_lookup" || pubkey || timestamp || unit || state)
/// Where `||` is concatenation and null fields use empty string.
///
/// # Arguments
///
/// * `pubkey` - 33-byte compressed secp256k1 public key
/// * `timestamp` - Unix timestamp
/// * `unit` - Optional unit filter
/// * `state` - Optional state filter
/// * `signature` - 64-byte BIP340 Schnorr signature
///
/// # Returns
///
/// `true` if the signature is valid, `false` otherwise.
pub fn verify_quote_lookup_signature(
    pubkey: &[u8],
    timestamp: u64,
    unit: Option<&str>,
    state: Option<&str>,
    signature: &[u8],
) -> bool {
    // Validate input lengths
    if pubkey.len() != 33 {
        return false;
    }
    if signature.len() != 64 {
        return false;
    }

    // Build the message to sign
    let message = build_signature_message(pubkey, timestamp, unit, state);

    // Create secp256k1 context
    let secp = Secp256k1::verification_only();

    // Parse the compressed pubkey and convert to x-only for BIP340
    let compressed_pubkey = match secp256k1::PublicKey::from_slice(pubkey) {
        Ok(pk) => pk,
        Err(e) => {
            warn!(error = %e, "Failed to parse compressed pubkey");
            return false;
        }
    };

    // BIP340 uses x-only public keys
    let (xonly_pubkey, _parity) = compressed_pubkey.x_only_public_key();

    // Parse the signature
    let schnorr_sig = match secp256k1::schnorr::Signature::from_slice(signature) {
        Ok(sig) => sig,
        Err(e) => {
            warn!(error = %e, "Failed to parse Schnorr signature");
            return false;
        }
    };

    // Create the message hash
    let msg = match Message::from_digest_slice(&message) {
        Ok(m) => m,
        Err(e) => {
            warn!(error = %e, "Failed to create message from hash");
            return false;
        }
    };

    // Verify the signature
    match secp.verify_schnorr(&schnorr_sig, &msg, &xonly_pubkey) {
        Ok(()) => true,
        Err(e) => {
            debug!(error = %e, "Schnorr signature verification failed");
            false
        }
    }
}

/// Build the message bytes for signature verification.
///
/// Format: SHA256("quote_lookup" || pubkey || timestamp || unit || state)
fn build_signature_message(
    pubkey: &[u8],
    timestamp: u64,
    unit: Option<&str>,
    state: Option<&str>,
) -> [u8; 32] {
    let mut hasher = Sha256::new();

    // Prefix
    hasher.update(b"quote_lookup");

    // Pubkey (raw bytes)
    hasher.update(pubkey);

    // Timestamp as string
    hasher.update(timestamp.to_string().as_bytes());

    // Unit (empty string if None)
    hasher.update(unit.unwrap_or(""));

    // State (empty string if None)
    hasher.update(state.unwrap_or(""));

    hasher.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitcoin::secp256k1::{Keypair, Secp256k1};

    fn create_test_keypair() -> (Keypair, [u8; 33]) {
        let secp = Secp256k1::new();
        let secret_key = secp256k1::SecretKey::from_slice(&[0xcd; 32]).unwrap();
        let keypair = Keypair::from_secret_key(&secp, &secret_key);
        let pubkey = keypair.public_key().serialize();
        (keypair, pubkey)
    }

    fn sign_quote_lookup(
        keypair: &Keypair,
        pubkey: &[u8],
        timestamp: u64,
        unit: Option<&str>,
        state: Option<&str>,
    ) -> [u8; 64] {
        let secp = Secp256k1::new();
        let message = build_signature_message(pubkey, timestamp, unit, state);
        let msg = Message::from_digest_slice(&message).unwrap();
        let sig = secp.sign_schnorr(&msg, keypair);
        sig.serialize()
    }

    #[test]
    fn test_signature_verification_valid() {
        let (keypair, pubkey) = create_test_keypair();
        let timestamp = 1700000000u64;

        let signature = sign_quote_lookup(&keypair, &pubkey, timestamp, None, None);

        assert!(verify_quote_lookup_signature(
            &pubkey,
            timestamp,
            None,
            None,
            &signature
        ));
    }

    #[test]
    fn test_signature_verification_with_filters() {
        let (keypair, pubkey) = create_test_keypair();
        let timestamp = 1700000000u64;
        let unit = Some("ehash");
        let state = Some("PAID");

        let signature = sign_quote_lookup(&keypair, &pubkey, timestamp, unit, state);

        assert!(verify_quote_lookup_signature(
            &pubkey,
            timestamp,
            unit,
            state,
            &signature
        ));
    }

    #[test]
    fn test_signature_verification_wrong_timestamp() {
        let (keypair, pubkey) = create_test_keypair();
        let timestamp = 1700000000u64;

        let signature = sign_quote_lookup(&keypair, &pubkey, timestamp, None, None);

        // Verify with different timestamp should fail
        assert!(!verify_quote_lookup_signature(
            &pubkey,
            timestamp + 1,
            None,
            None,
            &signature
        ));
    }

    #[test]
    fn test_signature_verification_wrong_unit() {
        let (keypair, pubkey) = create_test_keypair();
        let timestamp = 1700000000u64;

        let signature = sign_quote_lookup(&keypair, &pubkey, timestamp, Some("ehash"), None);

        // Verify with different unit should fail
        assert!(!verify_quote_lookup_signature(
            &pubkey,
            timestamp,
            Some("sat"),
            None,
            &signature
        ));
    }

    #[test]
    fn test_signature_verification_invalid_pubkey_length() {
        let signature = [0u8; 64];
        let short_pubkey = [0u8; 32]; // Should be 33 bytes

        assert!(!verify_quote_lookup_signature(
            &short_pubkey,
            1700000000,
            None,
            None,
            &signature
        ));
    }

    #[test]
    fn test_signature_verification_invalid_signature_length() {
        let (_, pubkey) = create_test_keypair();
        let short_signature = [0u8; 63]; // Should be 64 bytes

        assert!(!verify_quote_lookup_signature(
            &pubkey,
            1700000000,
            None,
            None,
            &short_signature
        ));
    }

    #[test]
    fn test_signature_verification_corrupted_signature() {
        let (keypair, pubkey) = create_test_keypair();
        let timestamp = 1700000000u64;

        let mut signature = sign_quote_lookup(&keypair, &pubkey, timestamp, None, None);
        // Corrupt the signature
        signature[0] ^= 0xff;

        assert!(!verify_quote_lookup_signature(
            &pubkey,
            timestamp,
            None,
            None,
            &signature
        ));
    }

    #[test]
    fn test_build_signature_message() {
        let pubkey = [0x02; 33];
        let timestamp = 1700000000u64;

        let msg1 = build_signature_message(&pubkey, timestamp, None, None);
        let msg2 = build_signature_message(&pubkey, timestamp, Some(""), Some(""));

        // None and empty string should produce the same message
        assert_eq!(msg1, msg2);
    }

    #[test]
    fn test_build_signature_message_different_inputs() {
        let pubkey = [0x02; 33];
        let timestamp = 1700000000u64;

        let msg1 = build_signature_message(&pubkey, timestamp, None, None);
        let msg2 = build_signature_message(&pubkey, timestamp, Some("ehash"), None);
        let msg3 = build_signature_message(&pubkey, timestamp, None, Some("PAID"));

        // Different inputs should produce different messages
        assert_ne!(msg1, msg2);
        assert_ne!(msg1, msg3);
        assert_ne!(msg2, msg3);
    }

    #[test]
    fn test_quote_record_to_response() {
        let record = crate::mint::QuoteRecord {
            quote_id: "ehash_abc123".to_string(),
            pubkey_hex: "02".repeat(33),
            amount: 1000,
            created_at: 1700000000,
            expires_at: 1700086400,
            status: QuoteStatus::Paid,
            share_hash_hex: "ab".repeat(32),
            block_found: false,
            tranche_index: 2,
            unit: "ehash-t2".to_string(),
        };

        let response = MintQuoteResponse::from(&record);

        assert_eq!(response.quote, "ehash_abc123");
        assert_eq!(response.request, "ab".repeat(32));
        assert!(response.paid);
        assert_eq!(response.state, "PAID");
        assert_eq!(response.expiry, 1700086400);
        assert_eq!(response.amount, Some(1000));
        assert_eq!(response.unit, Some("ehash-t2".to_string()));
        let json = serde_json::to_value(&response).unwrap();
        assert!(json.get("keyset_id").is_none());
    }

    #[test]
    fn test_quote_record_issued_to_response() {
        let record = crate::mint::QuoteRecord {
            quote_id: "ehash_abc123".to_string(),
            pubkey_hex: "02".repeat(33),
            amount: 1000,
            created_at: 1700000000,
            expires_at: 1700086400,
            status: QuoteStatus::Issued,
            share_hash_hex: "ab".repeat(32),
            block_found: true,
            tranche_index: 0,
            unit: "ehash-t0".to_string(),
        };

        let response = MintQuoteResponse::from(&record);

        assert!(!response.paid); // Issued quotes are not "paid" (already claimed)
        assert_eq!(response.state, "ISSUED");
    }
}
