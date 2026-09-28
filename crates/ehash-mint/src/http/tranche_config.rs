//! Tranche configuration endpoint.
//!
//! Exposes the mint's difficulty-tranche configuration so wallets and GUIs
//! can display accurate tranche metadata without hardcoding.

use axum::{extract::State, response::IntoResponse, Json};
use serde::{Deserialize, Serialize};

use super::KeysetLifecycleState;

/// Response for GET /v1/tranches
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrancheConfigResponse {
    /// Tranche entries with raw config and computed display values
    pub tranches: Vec<TrancheEntry>,
    /// Global mint configuration relevant to wallets
    pub global: GlobalConfig,
}

/// A single tranche with both raw and display representations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrancheEntry {
    /// Position index (0-based)
    pub index: usize,
    /// Cashu currency unit this tranche is quoted and minted in
    #[serde(default)]
    pub unit: String,
    /// Raw configuration as stored in the mint
    pub raw: RawTrancheConfig,
    /// Computed display-friendly values for UI rendering
    pub display: DisplayTrancheConfig,
}

/// Raw tranche config as defined in the mint's TOML.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawTrancheConfig {
    /// Minimum difficulty ratio (inclusive). Log-scale, typically 1e-10 to 10.0.
    pub floor: f64,
    /// Maximum difficulty ratio (exclusive). Log-scale, typically 1e-10 to 10.0.
    pub ceiling: f64,
    /// Maximum ehash tokens per share in this band
    pub base_reward: u64,
    /// Redemption weight for weighted pool allocation
    pub weight: u64,
}

/// Computed display values derived from raw config.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayTrancheConfig {
    /// Human-readable tier label
    pub tier_label: String,
    /// Payout multiplier relative to the lowest-weight tranche
    pub payout_multiplier: f64,
    /// Difficulty floor scaled to approximate absolute difficulty
    /// (floor * MAX_TARGET_DIFFICULTY where MAX_TARGET_DIFFICULTY = 2^48)
    pub difficulty_min: u64,
    /// Difficulty ceiling scaled to approximate absolute difficulty
    pub difficulty_max: u64,
    /// Fraction of the total difficulty range this tranche covers
    pub range_fraction: f64,
}

/// Global mint config relevant to wallet/GUI display.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalConfig {
    /// Number of configured tranches
    pub num_tranches: usize,
    /// Mint fee percentage deducted from payouts
    pub mint_fee_percent: f64,
    /// Blocks to wait for melting expiry
    pub melting_expiry_blocks: u64,
    /// Minimum LN payment to trigger keyset rotation (sats)
    pub ln_liquidity_threshold_sats: u64,
    /// Default minimum melt amount (sats)
    pub min_melt_sats: u64,
    /// Coinbase maturity blocks before payout ratio can be calculated
    pub coinbase_maturity_blocks: u64,
}

const MAX_TARGET_DIFFICULTY: f64 = (1u64 << 48) as f64;

const TIER_LABELS: &[&str] = &["Iron", "Bronze", "Silver", "Gold", "Firstfruit"];

/// GET /v1/tranches
///
/// Returns the mint's current tranche configuration with both raw and
/// display-friendly representations.
pub async fn get_tranches(State(state): State<KeysetLifecycleState>) -> impl IntoResponse {
    let tranches = state.manager.tranches();
    let config = state.manager.config();

    let min_weight = tranches.iter().map(|t| t.weight).min().unwrap_or(1).max(1);

    let entries: Vec<TrancheEntry> = tranches
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let tier_label = TIER_LABELS
                .get(i)
                .copied()
                .unwrap_or("Custom")
                .to_string();

            let payout_multiplier = t.weight as f64 / min_weight as f64;
            let difficulty_min = (t.floor * MAX_TARGET_DIFFICULTY) as u64;
            let difficulty_max = (t.ceiling * MAX_TARGET_DIFFICULTY) as u64;
            let range_fraction = t.ceiling - t.floor;

            TrancheEntry {
                index: i,
                unit: crate::mint::cdk_mint::tranche_unit_name(i),
                raw: RawTrancheConfig {
                    floor: t.floor,
                    ceiling: t.ceiling,
                    base_reward: t.base_reward,
                    weight: t.weight,
                },
                display: DisplayTrancheConfig {
                    tier_label,
                    payout_multiplier,
                    difficulty_min,
                    difficulty_max,
                    range_fraction,
                },
            }
        })
        .collect();

    let global = GlobalConfig {
        num_tranches: tranches.len(),
        mint_fee_percent: config.mint_fee_percent,
        melting_expiry_blocks: config.melting_expiry_blocks,
        ln_liquidity_threshold_sats: config.ln_liquidity_threshold_sats,
        min_melt_sats: config.default_min_melt_sats,
        coinbase_maturity_blocks: config.coinbase_maturity_blocks,
    };

    Json(TrancheConfigResponse {
        tranches: entries,
        global,
    })
}
