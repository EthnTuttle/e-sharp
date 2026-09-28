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
    /// Currency unit of the keyset (`ehash-t{i}`, or legacy `ehash` from
    /// mints that predate tranche units).
    #[serde(default = "legacy_unit")]
    pub unit: String,
    /// Current state name (Active, Calculating, Melting, Expired, Orphaned)
    pub state: String,
    /// Difficulty tranche index (indexes into /v1/tranches response)
    #[serde(default)]
    pub tranche_index: usize,
    /// Total ehash credited to this keyset at share time (informational)
    pub total_issued_ehash: u64,
    /// Outstanding signed supply (the payout basis), if the mint reports it
    #[serde(default)]
    pub outstanding_ehash: Option<u64>,
    /// Total ehash redeemed (for melting keysets)
    pub redeemed_ehash: u64,
    /// Melt info if keyset is in Melting state
    #[serde(default)]
    pub melt_info: Option<MeltInfo>,
    /// Hex hash of the found block this keyset rotated on (Calculating on a
    /// block, or Orphaned).
    #[serde(default)]
    pub block_hash: Option<String>,
}

fn legacy_unit() -> String {
    crate::units::LEGACY_UNIT.to_string()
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
    /// Block height when keyset entered Melting
    pub entered_at_height: u64,
    /// Block height at which melt window expires
    pub expires_at_height: u64,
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

/// Request to create a melt quote (CDK NUT-05 custom format)
#[derive(Debug, Clone, Serialize)]
pub struct MeltQuoteRequest {
    /// Payment method ("ehash")
    pub method: String,
    /// For ehash: keyset_id
    pub request: String,
    /// Unit of the keyset being melted (`ehash-t{i}` or legacy `ehash`)
    pub unit: String,
    /// Extra data: ehash_amount and bolt11
    #[serde(flatten)]
    pub extra: serde_json::Value,
}

/// Response from melt quote creation
#[derive(Debug, Clone, Deserialize)]
pub struct MeltQuoteResponse {
    /// Quote ID
    pub quote: String,
    /// Amount to be melted (ehash)
    pub amount: u64,
    /// Fee reserve (for Lightning fees)
    pub fee_reserve: u64,
    /// Quote state
    pub state: String,
    /// Expiry timestamp
    pub expiry: u64,
    /// Payment preimage (if paid)
    #[serde(default)]
    pub payment_preimage: Option<String>,
}

/// Request to execute a melt
#[derive(Debug, Clone, Serialize)]
pub struct MeltExecuteRequest {
    /// Quote ID
    pub quote: String,
    /// Proofs to spend
    pub inputs: Vec<ProofForMelt>,
}

/// Proof format for melt request
#[derive(Debug, Clone, Serialize)]
pub struct ProofForMelt {
    /// Amount
    pub amount: u64,
    /// Keyset ID
    pub id: String,
    /// Secret
    pub secret: String,
    /// C value (signature)
    #[serde(rename = "C")]
    pub c: String,
}

/// Response from melt execution
#[derive(Debug, Clone, Deserialize)]
pub struct MeltExecuteResponse {
    /// Quote ID
    pub quote: String,
    /// Amount melted
    pub amount: u64,
    /// Final state
    pub state: String,
    /// Payment preimage (proof of payment)
    #[serde(default)]
    pub payment_preimage: Option<String>,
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

    /// Create a melt quote for ehash tokens on `keyset_id`, in the unit
    /// the mint lists for that keyset.
    pub async fn create_melt_quote(
        &self,
        keyset_id: &str,
        ehash_amount: u64,
        bolt11: &str,
    ) -> Result<MeltQuoteResponse> {
        let directory =
            crate::units::KeysetDirectory::fetch(self.client(), self.base_url()).await?;
        let unit = directory
            .unit_of(keyset_id)
            .with_context(|| format!("Mint does not list keyset {}", keyset_id))?
            .to_string();
        self.create_melt_quote_in_unit(keyset_id, &unit, ehash_amount, bolt11)
            .await
    }

    /// Create a melt quote for ehash tokens on `keyset_id`, whose unit is
    /// `unit` (the mint refuses a quote unit that is not the keyset's).
    pub async fn create_melt_quote_in_unit(
        &self,
        keyset_id: &str,
        unit: &str,
        ehash_amount: u64,
        bolt11: &str,
    ) -> Result<MeltQuoteResponse> {
        let url = format!("{}/v1/melt/quote/ehash", self.base_url());

        // Encode keyset_id + ehash_amount + bolt11 into the `request` field as JSON.
        // CDK only persists `request` in the quote (extra_json is dropped after get_payment_quote),
        // so all data needed by make_payment must live in `request`.
        let request_json = serde_json::json!({
            "keyset_id": keyset_id,
            "ehash_amount": ehash_amount,
            "bolt11": bolt11
        })
        .to_string();

        let request = MeltQuoteRequest {
            method: "ehash".to_string(),
            request: request_json,
            unit: unit.to_string(),
            extra: serde_json::Value::Null,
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

        let quote: MeltQuoteResponse = response
            .json()
            .await
            .context("Failed to parse melt quote response")?;

        Ok(quote)
    }

    /// Execute a melt with proofs
    pub async fn execute_melt(
        &self,
        quote_id: &str,
        proofs: Vec<ProofForMelt>,
    ) -> Result<MeltExecuteResponse> {
        let url = format!("{}/v1/melt/ehash", self.base_url());

        let request = MeltExecuteRequest {
            quote: quote_id.to_string(),
            inputs: proofs,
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

        let result: MeltExecuteResponse = response
            .json()
            .await
            .context("Failed to parse melt response")?;

        Ok(result)
    }
}

/// Response from GET /v1/tranches
#[derive(Debug, Clone, Deserialize)]
pub struct TrancheConfigResponse {
    pub tranches: Vec<TrancheEntry>,
    pub global: GlobalConfig,
}

/// A single tranche with raw and display representations.
#[derive(Debug, Clone, Deserialize)]
pub struct TrancheEntry {
    pub index: usize,
    /// Currency unit of the tranche (`ehash-t{index}`); empty from mints
    /// that predate tranche units.
    #[serde(default)]
    pub unit: String,
    pub raw: RawTrancheConfig,
    pub display: DisplayTrancheConfig,
}

/// Raw tranche config as stored on the mint.
#[derive(Debug, Clone, Deserialize)]
pub struct RawTrancheConfig {
    pub floor: f64,
    pub ceiling: f64,
    pub base_reward: u64,
    pub weight: u64,
}

/// Computed display values for UI rendering.
#[derive(Debug, Clone, Deserialize)]
pub struct DisplayTrancheConfig {
    pub tier_label: String,
    pub payout_multiplier: f64,
    pub difficulty_min: u64,
    pub difficulty_max: u64,
    pub range_fraction: f64,
}

/// Global mint configuration relevant to wallets.
#[derive(Debug, Clone, Deserialize)]
pub struct GlobalConfig {
    pub num_tranches: usize,
    pub mint_fee_percent: f64,
    pub melting_expiry_blocks: u64,
    pub ln_liquidity_threshold_sats: u64,
    pub min_melt_sats: u64,
    pub coinbase_maturity_blocks: u64,
}

impl MintClient {
    /// Get tranche configuration from the mint
    pub async fn get_tranches(&self) -> Result<TrancheConfigResponse> {
        let url = format!("{}/v1/tranches", self.base_url());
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

        let config: TrancheConfigResponse = response
            .json()
            .await
            .context("Failed to parse tranche config response")?;

        Ok(config)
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

/// Select proofs of one keyset for `target_amount`: an exact combination
/// when one exists, otherwise largest-first greedy.
/// Returns indices of selected proofs and any overage
pub fn select_proofs_for_amount(
    token_store: &TokenStore,
    keyset_id: &str,
    target_amount: u64,
) -> Result<(Vec<usize>, u64)> {
    // Get proofs for this keyset with their indices, sorted by amount descending
    let mut indexed_proofs: Vec<(usize, u64)> = token_store
        .proofs
        .iter()
        .enumerate()
        .filter(|(_, p)| p.keyset_id == keyset_id)
        .map(|(i, p)| (i, p.amount))
        .collect();

    if let Some(exact) = crate::units::exact_subset(&indexed_proofs, target_amount) {
        return Ok((exact, 0));
    }

    indexed_proofs.sort_by(|a, b| b.1.cmp(&a.1)); // Sort descending by amount

    let mut selected_indices = Vec::new();
    let mut total_selected = 0u64;

    for (idx, amount) in indexed_proofs {
        if total_selected >= target_amount {
            break;
        }
        selected_indices.push(idx);
        total_selected += amount;
    }

    if total_selected < target_amount {
        anyhow::bail!(
            "Insufficient balance: have {} ehash, need {} ehash",
            total_selected,
            target_amount
        );
    }

    let overage = total_selected - target_amount;
    Ok((selected_indices, overage))
}

/// Convert StoredProof to ProofForMelt format
pub fn stored_proof_to_melt(proof: &crate::mint::StoredProof) -> ProofForMelt {
    ProofForMelt {
        amount: proof.amount,
        id: proof.keyset_id.clone(),
        secret: proof.secret.clone(),
        c: proof.c.clone(),
    }
}

/// Format timestamp as human-readable string
pub fn format_timestamp(ts: u64) -> String {
    use chrono::{TimeZone, Utc};
    Utc.timestamp_opt(ts as i64, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| ts.to_string())
}

/// Format blocks remaining until expiry
pub fn format_blocks_remaining(expires_at_height: u64, current_height: u64) -> String {
    if current_height >= expires_at_height {
        return "EXPIRED".to_string();
    }

    let remaining = expires_at_height - current_height;
    format!("{} blocks (~{})", remaining, format_block_duration(remaining))
}

/// Approximate block count as human-readable time (~10min per block)
fn format_block_duration(blocks: u64) -> String {
    let minutes = blocks * 10;
    if minutes < 60 {
        format!("{}m", minutes)
    } else if minutes < 1440 {
        format!("{}h", minutes / 60)
    } else {
        format!("{}d", minutes / 1440)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_blocks_remaining() {
        // Current height past expiry
        assert_eq!(format_blocks_remaining(100, 200), "EXPIRED");
        assert_eq!(format_blocks_remaining(100, 100), "EXPIRED");

        // 6 blocks remaining (~1h)
        let result = format_blocks_remaining(106, 100);
        assert!(result.contains("6 blocks"));
        assert!(result.contains("1h"));

        // 144 blocks remaining (~1d)
        let result = format_blocks_remaining(244, 100);
        assert!(result.contains("144 blocks"));
        assert!(result.contains("1d"));
    }

    #[test]
    fn test_list_meltable_keysets() {
        let keysets = vec![
            KeysetLifecycleInfo {
                keyset_id: "ks1".to_string(),
                unit: "ehash-t0".to_string(),
                state: "Melting".to_string(),
                tranche_index: 0,
                total_issued_ehash: 1000,
                outstanding_ehash: Some(1000),
                redeemed_ehash: 0,
                melt_info: Some(MeltInfo {
                    ehash_to_sat_ratio: 0.001,
                    available_sats: 1000,
                    remaining_sats: 1000,
                    min_melt_sats: 10,
                    entered_at_height: 100,
                    expires_at_height: u64::MAX,
                    bucketed_keysets: vec![],
                }),
                block_hash: None,
            },
            KeysetLifecycleInfo {
                keyset_id: "ks2".to_string(),
                unit: "ehash-t1".to_string(),
                state: "Active".to_string(),
                tranche_index: 1,
                total_issued_ehash: 500,
                outstanding_ehash: None,
                redeemed_ehash: 0,
                melt_info: None,
                block_hash: None,
            },
        ];

        let meltable = list_meltable_keysets(&keysets);
        assert_eq!(meltable.len(), 1);
        assert_eq!(meltable[0].keyset_id, "ks1");
    }

    #[test]
    fn select_prefers_an_exact_combination() {
        let proof = |keyset: &str, amount: u64, secret: &str| crate::mint::StoredProof {
            amount,
            keyset_id: keyset.into(),
            secret: secret.into(),
            c: "02".into(),
            mint_url: "m".into(),
        };
        let mut store = TokenStore::default();
        store.proofs = vec![
            proof("ks1", 6, "a"),
            proof("ks1", 4, "b"),
            proof("ks2", 2, "c"),
            proof("ks1", 4, "d"),
        ];
        // Greedy would take 6 + 4 and overpay; 4 + 4 is exact.
        let (mut idx, overage) = select_proofs_for_amount(&store, "ks1", 8).unwrap();
        idx.sort();
        assert_eq!((idx, overage), (vec![1, 3], 0));
        // No exact combination on ks1 (the ks2 proof is never used).
        let (_, overage) = select_proofs_for_amount(&store, "ks1", 3).unwrap();
        assert!(overage > 0);
        assert!(select_proofs_for_amount(&store, "ks1", 15).is_err());
    }
}
