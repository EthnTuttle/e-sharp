//! HTTP client for interacting with ehash mint.
//!
//! Implements NUT-28 style quote lookup with Schnorr authentication.

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::wallet::Wallet;

/// Quote state filter for queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuoteState {
    /// All quotes (no filter).
    #[default]
    All,
    /// Unpaid quotes only.
    Unpaid,
    /// Paid quotes only.
    Paid,
    /// Issued quotes only.
    Issued,
}

impl QuoteState {
    /// Converts to API string representation.
    pub fn as_str(&self) -> Option<&'static str> {
        match self {
            QuoteState::All => None,
            QuoteState::Unpaid => Some("UNPAID"),
            QuoteState::Paid => Some("PAID"),
            QuoteState::Issued => Some("ISSUED"),
        }
    }

    /// Parses from string.
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_uppercase().as_str() {
            "ALL" | "" => Some(QuoteState::All),
            "UNPAID" => Some(QuoteState::Unpaid),
            "PAID" => Some(QuoteState::Paid),
            "ISSUED" => Some(QuoteState::Issued),
            _ => None,
        }
    }
}

/// Request body for pubkey-based quote lookup.
#[derive(Debug, Clone, Serialize)]
pub struct QuoteLookupRequest {
    /// Compressed secp256k1 pubkey (hex).
    pub pubkey: String,
    /// Unix timestamp of the request.
    pub timestamp: u64,
    /// Unit filter (e.g., "sat", "ehash").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// State filter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// BIP340 Schnorr signature over the request.
    pub signature: String,
}

/// A quote returned from the mint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quote {
    /// Unique quote ID.
    pub quote: String,
    /// Amount in the unit specified.
    pub amount: u64,
    /// Unit (e.g., "sat", "ehash").
    pub unit: String,
    /// Quote state.
    pub state: String,
    /// Expiration timestamp.
    #[serde(default)]
    pub expiry: Option<u64>,
    /// Creation timestamp.
    #[serde(default)]
    pub created_at: Option<DateTime<Utc>>,
    /// Description/memo.
    #[serde(default)]
    pub description: Option<String>,
}

/// Response from quote lookup endpoint.
#[derive(Debug, Clone, Deserialize)]
pub struct QuoteLookupResponse {
    /// List of quotes.
    pub quotes: Vec<Quote>,
}

/// Single quote detail response.
#[derive(Debug, Clone, Deserialize)]
pub struct QuoteDetailResponse {
    /// Quote ID.
    pub quote: String,
    /// Amount.
    pub amount: u64,
    /// Unit.
    pub unit: String,
    /// State.
    pub state: String,
    /// Expiration timestamp.
    #[serde(default)]
    pub expiry: Option<u64>,
    /// Creation timestamp.
    #[serde(default)]
    pub created_at: Option<DateTime<Utc>>,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Request hash (for minting).
    #[serde(default)]
    pub request: Option<String>,
}

/// HTTP client for mint API.
pub struct MintClient {
    client: Client,
    base_url: String,
}

impl MintClient {
    /// Creates a new mint client.
    pub fn new(base_url: &str) -> Self {
        Self {
            client: Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
        }
    }

    /// Get the base URL.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Get the underlying HTTP client.
    pub fn client(&self) -> &Client {
        &self.client
    }

    /// Queries quotes by pubkey using NUT-28 authentication.
    ///
    /// The signature is computed over:
    /// `SHA256("quote_lookup" || pubkey_bytes || timestamp_string || unit || state)`
    pub async fn query_quotes_by_pubkey(
        &self,
        wallet: &Wallet,
        unit: Option<&str>,
        state: QuoteState,
    ) -> Result<Vec<Quote>> {
        let pubkey_hex = wallet.public_key_hex();
        let pubkey_bytes = wallet.public_key_bytes();
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("System time before Unix epoch")?
            .as_secs();

        // Build signature message using raw pubkey bytes (not hex)
        let message = build_signature_message(&pubkey_bytes, timestamp, unit, state);
        let signature = wallet.sign_schnorr(&message);

        let request = QuoteLookupRequest {
            pubkey: pubkey_hex,
            timestamp,
            unit: unit.map(|s| s.to_string()),
            state: state.as_str().map(|s| s.to_string()),
            signature,
        };

        let url = format!("{}/v1/mint/quote/ehash/pubkey", self.base_url);
        let response = self
            .client
            .post(&url)
            .json(&request)
            .send()
            .await
            .context("Failed to connect to mint")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("Mint returned error {}: {}", status, body);
        }

        let lookup_response: QuoteLookupResponse = response
            .json()
            .await
            .context("Failed to parse quote response")?;

        Ok(lookup_response.quotes)
    }

    /// Gets details for a specific quote.
    pub async fn get_quote(&self, quote_id: &str) -> Result<QuoteDetailResponse> {
        let url = format!("{}/v1/mint/quote/ehash/{}", self.base_url, quote_id);
        let response = self
            .client
            .get(&url)
            .send()
            .await
            .context("Failed to connect to mint")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("Mint returned error {}: {}", status, body);
        }

        let quote: QuoteDetailResponse = response
            .json()
            .await
            .context("Failed to parse quote response")?;

        Ok(quote)
    }

    /// Checks if the mint is reachable.
    #[allow(dead_code)]
    pub async fn health_check(&self) -> Result<bool> {
        let url = format!("{}/v1/info", self.base_url);
        match self.client.get(&url).send().await {
            Ok(response) => Ok(response.status().is_success()),
            Err(_) => Ok(false),
        }
    }
}

/// Builds the message to sign for quote lookup.
///
/// Format: SHA256("quote_lookup" || pubkey_bytes || timestamp_string || unit || state)
/// Note: timestamp is encoded as decimal string, not binary
fn build_signature_message(
    pubkey_bytes: &[u8],
    timestamp: u64,
    unit: Option<&str>,
    state: QuoteState,
) -> [u8; 32] {
    let mut hasher = Sha256::new();

    // Prefix
    hasher.update(b"quote_lookup");

    // Pubkey (raw bytes, not hex)
    hasher.update(pubkey_bytes);

    // Timestamp as string (decimal)
    hasher.update(timestamp.to_string().as_bytes());

    // Unit (empty string if None, so we just skip update if None)
    if let Some(u) = unit {
        hasher.update(u.as_bytes());
    }

    // State (empty string if None)
    if let Some(s) = state.as_str() {
        hasher.update(s.as_bytes());
    }

    let result = hasher.finalize();
    let mut message = [0u8; 32];
    message.copy_from_slice(&result);
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quote_state_str() {
        assert_eq!(QuoteState::All.as_str(), None);
        assert_eq!(QuoteState::Unpaid.as_str(), Some("UNPAID"));
        assert_eq!(QuoteState::Paid.as_str(), Some("PAID"));
        assert_eq!(QuoteState::Issued.as_str(), Some("ISSUED"));
    }

    #[test]
    fn test_quote_state_parse() {
        assert_eq!(QuoteState::from_str("all"), Some(QuoteState::All));
        assert_eq!(QuoteState::from_str("UNPAID"), Some(QuoteState::Unpaid));
        assert_eq!(QuoteState::from_str("paid"), Some(QuoteState::Paid));
        assert_eq!(QuoteState::from_str("invalid"), None);
    }

    #[test]
    fn test_signature_message() {
        let pubkey = [0x02u8; 33]; // Dummy pubkey bytes
        let msg1 = build_signature_message(&pubkey, 12345, None, QuoteState::All);
        let msg2 = build_signature_message(&pubkey, 12345, Some("sat"), QuoteState::All);
        let msg3 = build_signature_message(&pubkey, 12345, None, QuoteState::Paid);

        // All should be different
        assert_ne!(msg1, msg2);
        assert_ne!(msg1, msg3);
        assert_ne!(msg2, msg3);

        // Same inputs should produce same output
        let msg1_again = build_signature_message(&pubkey, 12345, None, QuoteState::All);
        assert_eq!(msg1, msg1_again);
    }
}
