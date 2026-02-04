//! Melt command implementation for ehash-cli.
//!
//! Allows users to convert ehash tokens to sats via Lightning invoices.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::client::MintClient;
use crate::mint::TokenStore;

/// Keyset lifecycle info from mint
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeysetLifecycleInfo {
    /// Keyset ID
    pub keyset_id: String,
    /// Current state name (Active, Calculating, Melting, Expired, Orphaned)
    pub state: String,
    /// Total ehash issued against this keyset
    pub total_issued_ehash: u64,
    /// Total ehash redeemed (for melting keysets)
    pub redeemed_ehash: u64,
    /// Melt info if keyset is in Melting state
    #[serde(default)]
    pub melt_info: Option<MeltInfo>,
}

/// Melt info for a keyset in Melting state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeltInfo {
    /// Sats per ehash (fixed ratio)
    pub ehash_to_sat_ratio: f64,
    /// Total sats available for redemption
    pub available_sats: u64,
    /// Remaining sats (available - redeemed)
    pub remaining_sats: u64,
    /// Minimum melt amount in sats
    pub min_melt_sats: u64,
    /// Unix timestamp when keyset entered Melting
    pub entered_at: u64,
    /// Unix timestamp when melt window expires
    pub expires_at: u64,
    /// Keyset IDs bucketed with this payout
    #[serde(default)]
    pub bucketed_keysets: Vec<String>,
}

/// Response from keyset lifecycle endpoint
#[derive(Debug, Clone, Deserialize)]
pub struct KeysetLifecycleResponse {
    pub keysets: Vec<KeysetLifecycleInfo>,
}

/// Request for melt preview
#[derive(Debug, Clone, Serialize)]
pub struct MeltPreviewRequest {
    pub keyset_id: String,
    pub ehash_amount: u64,
}

/// Response from melt preview
#[derive(Debug, Clone, Deserialize)]
pub struct MeltPreviewResponse {
    pub keyset_id: String,
    pub ehash_amount: u64,
    pub sat_amount: u64,
    pub ehash_to_sat_ratio: f64,
    pub allowed: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

impl MintClient {
    /// Get all keyset lifecycles from the mint
    pub async fn get_keysets_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>> {
        let url = format!("{}/v1/keysets/lifecycle", self.base_url());
        let response = self
            .client()
            .get(&url)
            .send()
            .await
            .context("Failed to connect to mint")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("Mint returned error {}: {}", status, body);
        }

        let lifecycle_response: KeysetLifecycleResponse = response
            .json()
            .await
            .context("Failed to parse lifecycle response")?;

        Ok(lifecycle_response.keysets)
    }

    /// Preview a melt operation
    pub async fn melt_preview(
        &self,
        keyset_id: &str,
        ehash_amount: u64,
    ) -> Result<MeltPreviewResponse> {
        let url = format!("{}/v1/keysets/melt/preview", self.base_url());
        let request = MeltPreviewRequest {
            keyset_id: keyset_id.to_string(),
            ehash_amount,
        };

        let response = self
            .client()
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

        let preview: MeltPreviewResponse = response
            .json()
            .await
            .context("Failed to parse melt preview response")?;

        Ok(preview)
    }
}

/// List meltable keysets (those in Melting state)
pub fn list_meltable_keysets(keysets: &[KeysetLifecycleInfo]) -> Vec<&KeysetLifecycleInfo> {
    keysets
        .iter()
        .filter(|k| k.state.to_lowercase() == "melting" && k.melt_info.is_some())
        .collect()
}

/// Get tokens available for melting from a specific keyset
pub fn get_meltable_tokens<'a>(
    token_store: &'a TokenStore,
    keyset_id: &str,
) -> Vec<&'a crate::mint::StoredProof> {
    token_store
        .proofs
        .iter()
        .filter(|p| p.keyset_id == keyset_id)
        .collect()
}

/// Calculate total ehash available for melting from a keyset
pub fn calculate_meltable_balance(token_store: &TokenStore, keyset_id: &str) -> u64 {
    token_store
        .proofs
        .iter()
        .filter(|p| p.keyset_id == keyset_id)
        .map(|p| p.amount)
        .sum()
}

/// Format timestamp as human-readable string
pub fn format_timestamp(ts: u64) -> String {
    use chrono::{TimeZone, Utc};
    Utc.timestamp_opt(ts as i64, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| ts.to_string())
}

/// Format duration until expiry
pub fn format_time_remaining(expires_at: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    if expires_at <= now {
        return "EXPIRED".to_string();
    }

    let remaining = expires_at - now;
    if remaining < 60 {
        format!("{}s", remaining)
    } else if remaining < 3600 {
        format!("{}m", remaining / 60)
    } else if remaining < 86400 {
        format!("{}h {}m", remaining / 3600, (remaining % 3600) / 60)
    } else {
        format!("{}d {}h", remaining / 86400, (remaining % 86400) / 3600)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_time_remaining() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        // Past timestamp
        assert_eq!(format_time_remaining(now - 100), "EXPIRED");

        // Future timestamps (can't test exact values due to timing)
        let result = format_time_remaining(now + 30);
        assert!(result.ends_with('s'));

        let result = format_time_remaining(now + 3600);
        assert!(result.contains('m'));
    }

    #[test]
    fn test_list_meltable_keysets() {
        let keysets = vec![
            KeysetLifecycleInfo {
                keyset_id: "ks1".to_string(),
                state: "Melting".to_string(),
                total_issued_ehash: 1000,
                redeemed_ehash: 0,
                melt_info: Some(MeltInfo {
                    ehash_to_sat_ratio: 0.001,
                    available_sats: 1000,
                    remaining_sats: 1000,
                    min_melt_sats: 10,
                    entered_at: 0,
                    expires_at: u64::MAX,
                    bucketed_keysets: vec![],
                }),
            },
            KeysetLifecycleInfo {
                keyset_id: "ks2".to_string(),
                state: "Active".to_string(),
                total_issued_ehash: 500,
                redeemed_ehash: 0,
                melt_info: None,
            },
        ];

        let meltable = list_meltable_keysets(&keysets);
        assert_eq!(meltable.len(), 1);
        assert_eq!(meltable[0].keyset_id, "ks1");
    }
}
