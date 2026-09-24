//! Configuration for keyset lifecycle management.

use serde::{Deserialize, Serialize};

/// Configuration for keyset lifecycle management.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct KeysetLifecycleConfig {
    /// Bitcoin consensus: 100 blocks for coinbase maturity.
    /// This is how long we wait after a block is found before the coinbase
    /// can be spent and the payout ratio can be calculated.
    #[serde(default = "default_coinbase_maturity")]
    pub coinbase_maturity_blocks: u64,

    /// How many blocks users have to melt tokens after keyset enters MELTING state.
    /// After this many blocks, unredeemed tokens are forfeited.
    /// Default: 2016 blocks (~2 weeks / one difficulty epoch).
    #[serde(default = "default_melting_expiry_blocks")]
    pub melting_expiry_blocks: u64,

    /// Minimum LN payment amount (in sats) required to trigger keyset rotation.
    /// Payments below this threshold are accumulated but don't trigger rotation.
    #[serde(default = "default_ln_threshold")]
    pub ln_liquidity_threshold_sats: u64,

    /// Mint fee percentage deducted from payout before ratio calculation.
    /// For example, 2.0 means 2% fee.
    #[serde(default = "default_mint_fee")]
    pub mint_fee_percent: f64,

    /// Default minimum melt amount (in sats) per keyset.
    /// Users cannot melt for less than this amount.
    #[serde(default = "default_min_melt")]
    pub default_min_melt_sats: u64,

    /// How often to check for state transitions (in seconds).
    /// This controls the background task that checks for:
    /// - Keysets that have reached 100 confirmations
    /// - Keysets that have exceeded their melting duration
    #[serde(default = "default_check_interval")]
    pub state_check_interval_secs: u64,

    /// Mock coinbase value for dev/testing.
    /// When set, this value is used instead of querying Bitcoin RPC.
    /// In production, this should be None and Bitcoin RPC should be used.
    #[serde(default)]
    pub mock_coinbase_sats: Option<u64>,

    /// Whether to rotate keysets when the network difficulty retargets.
    ///
    /// A `difficulty_ratio` of 0.01 means different absolute work under
    /// difficulty 50T than under 80T, so shares from different epochs must not
    /// share a payout pool. Rotating at the boundary keeps each pool internally
    /// comparable. Disable only if you need pre-retarget behaviour.
    #[serde(default = "default_retarget_detection_enabled")]
    pub retarget_detection_enabled: bool,

    /// Require the tip height to sit on a 2016-block epoch boundary before
    /// treating an nBits change as a retarget.
    ///
    /// On mainnet and signet difficulty only ever changes at
    /// `height % 2016 == 0`, so this filters out spurious detections — notably
    /// testnet3's min-difficulty rule, which flaps nBits between blocks. Turn it
    /// off only on chains with irregular retargets (e.g. regtest tests).
    #[serde(default = "default_retarget_require_epoch_boundary")]
    pub retarget_require_epoch_boundary: bool,

    /// How often (in seconds) to poll Bitcoin RPC for the chain tip's height and
    /// nBits, as a backstop for the Sv2 `ChainTipUpdate` stream.
    ///
    /// Only used when `[bitcoin_rpc]` is configured. Zero disables polling.
    #[serde(default = "default_retarget_poll_interval")]
    pub retarget_poll_interval_secs: u64,
}

impl Default for KeysetLifecycleConfig {
    fn default() -> Self {
        Self {
            coinbase_maturity_blocks: default_coinbase_maturity(),
            melting_expiry_blocks: default_melting_expiry_blocks(),
            ln_liquidity_threshold_sats: default_ln_threshold(),
            mint_fee_percent: default_mint_fee(),
            default_min_melt_sats: default_min_melt(),
            state_check_interval_secs: default_check_interval(),
            mock_coinbase_sats: None,
            retarget_detection_enabled: default_retarget_detection_enabled(),
            retarget_require_epoch_boundary: default_retarget_require_epoch_boundary(),
            retarget_poll_interval_secs: default_retarget_poll_interval(),
        }
    }
}

impl KeysetLifecycleConfig {
    /// Create a new config with default values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Calculate the fee amount in sats for a given payout amount.
    pub fn calculate_fee_sats(&self, total_sats: u64) -> u64 {
        (total_sats as f64 * self.mint_fee_percent / 100.0) as u64
    }

    /// Calculate available sats after fee deduction.
    pub fn calculate_available_sats(&self, total_sats: u64) -> u64 {
        total_sats.saturating_sub(self.calculate_fee_sats(total_sats))
    }

    /// Calculate the ehash to sat ratio for a payout.
    /// Returns (ratio, available_sats).
    pub fn calculate_ratio(&self, total_sats: u64, total_ehash: u64) -> (f64, u64) {
        let available_sats = self.calculate_available_sats(total_sats);
        let ratio = if total_ehash > 0 {
            available_sats as f64 / total_ehash as f64
        } else {
            0.0
        };
        (ratio, available_sats)
    }

    /// Calculate weighted redemption ratios across difficulty tranches.
    ///
    /// This implements the "single pool, tiered claims" model: one sat pool is
    /// divided across N tranches by their weighted contribution. Higher-weight
    /// tranches receive a larger share of the pool per ehash, rewarding miners
    /// who accept higher variance by targeting higher difficulty.
    ///
    /// # Formula
    ///
    /// ```text
    /// weighted_total = Σ(weight_i * issued_ehash_i)
    /// pool_share_i   = (weight_i * issued_ehash_i) / weighted_total
    /// available_i    = floor(pool_share_i * total_available_sats)
    /// ratio_i        = available_i / issued_ehash_i
    /// ```
    ///
    /// # Arguments
    ///
    /// * `total_sats` - Total sats from payout trigger (coinbase or LN payment)
    /// * `tranche_issuances` - `(tranche_index, total_issued_ehash)` per keyset
    /// * `tranche_weights` - Weight array indexed by tranche position
    ///
    /// # Returns
    ///
    /// Vec of `(ehash_to_sat_ratio, available_sats)` in input order. The
    /// slices sum to at most the post-fee pool; see [`Self::split_weighted_pool`]
    /// for the rounding remainder and the all-zero case.
    pub fn calculate_weighted_ratios(
        &self,
        total_sats: u64,
        tranche_issuances: &[(usize, u64)],
        tranche_weights: &[u64],
    ) -> Vec<(f64, u64)> {
        Self::split_weighted_pool(
            self.calculate_available_sats(total_sats),
            tranche_issuances,
            tranche_weights,
        )
    }

    /// Split an already fee-deducted pool of `available_sats` by weighted
    /// issuance, as described on [`Self::calculate_weighted_ratios`].
    ///
    /// Floor division leaves a remainder, and when no keyset has weighted
    /// issuance every slice is zero. In both cases the unallocated sats are the
    /// caller's to keep track of — the payout path carries them forward rather
    /// than dropping them.
    pub fn split_weighted_pool(
        available_sats: u64,
        tranche_issuances: &[(usize, u64)],
        tranche_weights: &[u64],
    ) -> Vec<(f64, u64)> {
        // Calculate weighted total: sum(weight_i * issued_ehash_i)
        let weighted_total: u128 = tranche_issuances
            .iter()
            .map(|(tranche_index, issued_ehash)| {
                let weight = tranche_weights.get(*tranche_index).copied().unwrap_or(0);
                weight as u128 * *issued_ehash as u128
            })
            .sum();

        if weighted_total == 0 {
            return tranche_issuances.iter().map(|_| (0.0, 0u64)).collect();
        }

        tranche_issuances
            .iter()
            .map(|(tranche_index, issued_ehash)| {
                let weight = tranche_weights.get(*tranche_index).copied().unwrap_or(0);
                let weighted_contribution = weight as u128 * *issued_ehash as u128;

                // pool_share * available_sats using integer math with floor division
                let tranche_available =
                    (weighted_contribution * available_sats as u128 / weighted_total) as u64;

                let ratio = if *issued_ehash > 0 {
                    tranche_available as f64 / *issued_ehash as f64
                } else {
                    0.0
                };

                (ratio, tranche_available)
            })
            .collect()
    }
}

fn default_coinbase_maturity() -> u64 {
    100 // Bitcoin consensus rule
}

fn default_melting_expiry_blocks() -> u64 {
    2016 // One difficulty epoch (~2 weeks)
}

fn default_ln_threshold() -> u64 {
    1_000_000 // 1M sats (0.01 BTC)
}

fn default_mint_fee() -> f64 {
    2.0 // 2% fee
}

fn default_min_melt() -> u64 {
    1000 // 1k sats minimum melt
}

fn default_check_interval() -> u64 {
    60 // Check every minute
}

fn default_retarget_detection_enabled() -> bool {
    true // Epoch separation matters for fair distribution
}

fn default_retarget_require_epoch_boundary() -> bool {
    true // Mainnet/signet only retarget at height % 2016 == 0
}

fn default_retarget_poll_interval() -> u64 {
    600 // Every 10 minutes — roughly one block
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = KeysetLifecycleConfig::default();
        assert_eq!(config.coinbase_maturity_blocks, 100);
        assert_eq!(config.melting_expiry_blocks, 2016);
        assert_eq!(config.ln_liquidity_threshold_sats, 1_000_000);
        assert!((config.mint_fee_percent - 2.0).abs() < f64::EPSILON);
        assert_eq!(config.default_min_melt_sats, 1000);
        assert_eq!(config.state_check_interval_secs, 60);
        // Epoch separation is a fund-fairness property, so it must be on unless
        // an operator explicitly turns it off.
        assert!(config.retarget_detection_enabled);
        assert!(config.retarget_require_epoch_boundary);
        assert_eq!(config.retarget_poll_interval_secs, 600);
    }

    /// An operator's existing config predates the retarget keys. Deserializing it
    /// must leave epoch separation enabled rather than silently defaulting to off
    /// — a missing key must not change payout fairness on upgrade.
    ///
    /// Uses JSON rather than TOML only because `serde_json` is already a
    /// dependency; it exercises the same `#[serde(default = ...)]` attributes.
    #[test]
    fn test_retarget_fields_default_when_absent() {
        let json = r#"{
            "coinbase_maturity_blocks": 100,
            "melting_expiry_blocks": 2016,
            "ln_liquidity_threshold_sats": 1000000,
            "mint_fee_percent": 2.0,
            "default_min_melt_sats": 1000,
            "state_check_interval_secs": 60
        }"#;
        let config: KeysetLifecycleConfig =
            serde_json::from_str(json).expect("legacy config without retarget keys must parse");

        assert!(
            config.retarget_detection_enabled,
            "retarget detection must default ON for configs predating the field"
        );
        assert!(config.retarget_require_epoch_boundary);
        assert_eq!(config.retarget_poll_interval_secs, 600);
    }

    /// The fields are still explicitly settable (regtest has `powNoRetargeting`,
    /// so tests there need the boundary requirement off).
    #[test]
    fn test_retarget_fields_honour_explicit_values() {
        let json = r#"{
            "coinbase_maturity_blocks": 100,
            "melting_expiry_blocks": 2016,
            "ln_liquidity_threshold_sats": 1000000,
            "mint_fee_percent": 2.0,
            "default_min_melt_sats": 1000,
            "state_check_interval_secs": 60,
            "retarget_detection_enabled": false,
            "retarget_require_epoch_boundary": false,
            "retarget_poll_interval_secs": 30
        }"#;
        let config: KeysetLifecycleConfig = serde_json::from_str(json).expect("parses");

        assert!(!config.retarget_detection_enabled);
        assert!(!config.retarget_require_epoch_boundary);
        assert_eq!(config.retarget_poll_interval_secs, 30);
    }

    #[test]
    fn test_fee_calculation() {
        let config = KeysetLifecycleConfig::default(); // 2% fee

        // 1M sats -> 20k fee
        assert_eq!(config.calculate_fee_sats(1_000_000), 20_000);

        // 1M sats -> 980k available
        assert_eq!(config.calculate_available_sats(1_000_000), 980_000);
    }

    #[test]
    fn test_ratio_calculation() {
        let config = KeysetLifecycleConfig::default(); // 2% fee

        // 1M sats payout, 1M ehash issued
        // After 2% fee: 980k sats available
        // Ratio: 980k / 1M = 0.98
        let (ratio, available) = config.calculate_ratio(1_000_000, 1_000_000);
        assert_eq!(available, 980_000);
        assert!((ratio - 0.98).abs() < 0.001);
    }

    #[test]
    fn test_ratio_with_zero_ehash() {
        let config = KeysetLifecycleConfig::default();
        let (ratio, available) = config.calculate_ratio(1_000_000, 0);
        assert_eq!(available, 980_000);
        assert!((ratio - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_fee_truncation_small_amounts() {
        let config = KeysetLifecycleConfig::default(); // 2% fee
                                                       // 1 sat: 2% = 0.02, truncated to 0 fee — miner gets full sat
        assert_eq!(config.calculate_fee_sats(1), 0);
        assert_eq!(config.calculate_available_sats(1), 1);
        // 49 sats: 2% = 0.98, truncated to 0 fee
        assert_eq!(config.calculate_fee_sats(49), 0);
        assert_eq!(config.calculate_available_sats(49), 49);
        // 50 sats: 2% = 1.0, fee = 1
        assert_eq!(config.calculate_fee_sats(50), 1);
        assert_eq!(config.calculate_available_sats(50), 49);
    }

    #[test]
    fn test_zero_fee_percent() {
        let config = KeysetLifecycleConfig {
            mint_fee_percent: 0.0,
            ..Default::default()
        };
        assert_eq!(config.calculate_fee_sats(1_000_000), 0);
        assert_eq!(config.calculate_available_sats(1_000_000), 1_000_000);
        assert_eq!(config.calculate_fee_sats(1), 0);
        assert_eq!(config.calculate_available_sats(1), 1);
    }

    #[test]
    fn test_fee_large_amounts_no_overflow() {
        let config = KeysetLifecycleConfig::default(); // 2% fee
                                                       // Use u64::MAX / 100 to stay within safe f64 range
        let large = u64::MAX / 100;
        let fee = config.calculate_fee_sats(large);
        let available = config.calculate_available_sats(large);
        assert!(available <= large, "available should not exceed input");
        assert_eq!(available, large.saturating_sub(fee));
    }

    #[test]
    fn test_weighted_ratios_single_tranche() {
        let config = KeysetLifecycleConfig::default(); // 2% fee

        // Single tranche with weight 1, same as calculate_ratio
        let issuances = vec![(0, 1_000_000u64)];
        let weights = vec![1u64];
        let results = config.calculate_weighted_ratios(1_000_000, &issuances, &weights);

        assert_eq!(results.len(), 1);
        let (ratio, available) = results[0];
        assert_eq!(available, 980_000);
        assert!((ratio - 0.98).abs() < 0.001);
    }

    #[test]
    fn test_weighted_ratios_equal_weights() {
        let config = KeysetLifecycleConfig::default(); // 2% fee

        // Two tranches, equal weights, equal issuance -> equal split
        let issuances = vec![(0, 500_000u64), (1, 500_000u64)];
        let weights = vec![1u64, 1u64];
        let results = config.calculate_weighted_ratios(1_000_000, &issuances, &weights);

        assert_eq!(results.len(), 2);
        // Each gets half of 980k = 490k
        assert_eq!(results[0].1, 490_000);
        assert_eq!(results[1].1, 490_000);
        // ratio = 490k / 500k = 0.98
        assert!((results[0].0 - 0.98).abs() < 0.001);
        assert!((results[1].0 - 0.98).abs() < 0.001);
    }

    #[test]
    fn test_weighted_ratios_unequal_weights() {
        let config = KeysetLifecycleConfig {
            mint_fee_percent: 0.0,
            ..Default::default()
        };

        // Two tranches with equal issuance but different weights.
        // Weight 3 and weight 1, each issued 1000 ehash.
        // weighted_total = 3*1000 + 1*1000 = 4000
        // tranche 0 share: 3000/4000 = 0.75 -> 750 sats
        // tranche 1 share: 1000/4000 = 0.25 -> 250 sats
        let issuances = vec![(0, 1_000u64), (1, 1_000u64)];
        let weights = vec![3u64, 1u64];
        let results = config.calculate_weighted_ratios(1_000, &issuances, &weights);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].1, 750);
        assert_eq!(results[1].1, 250);
        // ratio for tranche 0: 750/1000 = 0.75
        assert!((results[0].0 - 0.75).abs() < 0.001);
        // ratio for tranche 1: 250/1000 = 0.25
        assert!((results[1].0 - 0.25).abs() < 0.001);
    }

    #[test]
    fn test_weighted_ratios_unequal_issuance() {
        let config = KeysetLifecycleConfig {
            mint_fee_percent: 0.0,
            ..Default::default()
        };

        // Same weight (1), but different issuance amounts.
        // Tranche 0 issued 3000, tranche 1 issued 1000.
        // weighted_total = 1*3000 + 1*1000 = 4000
        // tranche 0 share: 3000/4000 = 0.75 -> 750 sats
        // tranche 1 share: 1000/4000 = 0.25 -> 250 sats
        let issuances = vec![(0, 3_000u64), (1, 1_000u64)];
        let weights = vec![1u64, 1u64];
        let results = config.calculate_weighted_ratios(1_000, &issuances, &weights);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].1, 750);
        assert_eq!(results[1].1, 250);
        // ratio for tranche 0: 750/3000 = 0.25
        assert!((results[0].0 - 0.25).abs() < 0.001);
        // ratio for tranche 1: 250/1000 = 0.25
        assert!((results[1].0 - 0.25).abs() < 0.001);
    }

    #[test]
    fn test_weighted_ratios_zero_total_issuance() {
        let config = KeysetLifecycleConfig::default();

        // All issuances are zero -> weighted_total is 0
        let issuances = vec![(0, 0u64), (1, 0u64)];
        let weights = vec![1u64, 2u64];
        let results = config.calculate_weighted_ratios(1_000_000, &issuances, &weights);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0], (0.0, 0));
        assert_eq!(results[1], (0.0, 0));
    }

    #[test]
    fn test_weighted_ratios_one_tranche_zero_issuance() {
        let config = KeysetLifecycleConfig {
            mint_fee_percent: 0.0,
            ..Default::default()
        };

        // Tranche 0 has issuance, tranche 1 has none.
        // weighted_total = 2*1000 + 3*0 = 2000
        // tranche 0: 2000/2000 * 1000 = 1000 sats
        // tranche 1: 0/2000 * 1000 = 0 sats
        let issuances = vec![(0, 1_000u64), (1, 0u64)];
        let weights = vec![2u64, 3u64];
        let results = config.calculate_weighted_ratios(1_000, &issuances, &weights);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].1, 1_000);
        assert!((results[0].0 - 1.0).abs() < 0.001);
        assert_eq!(results[1].1, 0);
        assert!((results[1].0 - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_weighted_ratios_floor_division_remainder() {
        let config = KeysetLifecycleConfig {
            mint_fee_percent: 0.0,
            ..Default::default()
        };

        // Three tranches, equal weights, equal issuance.
        // 100 sats / 3 = 33 each, remainder 1 sat unclaimed.
        let issuances = vec![(0, 1_000u64), (1, 1_000u64), (2, 1_000u64)];
        let weights = vec![1u64, 1u64, 1u64];
        let results = config.calculate_weighted_ratios(100, &issuances, &weights);

        assert_eq!(results.len(), 3);
        assert_eq!(results[0].1, 33);
        assert_eq!(results[1].1, 33);
        assert_eq!(results[2].1, 33);
        // Total allocated is 99, remainder 1 sat goes unclaimed (operator keeps it)
        let total_allocated: u64 = results.iter().map(|(_, sats)| sats).sum();
        assert_eq!(total_allocated, 99);
        assert!(total_allocated <= 100);
    }

    #[test]
    fn test_weighted_ratios_with_fee() {
        let config = KeysetLifecycleConfig {
            mint_fee_percent: 10.0,
            ..Default::default()
        };

        // 1000 sats, 10% fee -> 900 available
        // Single tranche gets all 900
        let issuances = vec![(0, 1_000u64)];
        let weights = vec![1u64];
        let results = config.calculate_weighted_ratios(1_000, &issuances, &weights);

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].1, 900);
        assert!((results[0].0 - 0.9).abs() < 0.001);
    }

    #[test]
    fn test_weighted_ratios_empty_input() {
        let config = KeysetLifecycleConfig::default();

        let issuances: Vec<(usize, u64)> = vec![];
        let weights = vec![1u64, 2u64];
        let results = config.calculate_weighted_ratios(1_000_000, &issuances, &weights);

        assert!(results.is_empty());
    }

    #[test]
    fn test_weighted_ratios_weight_out_of_bounds() {
        let config = KeysetLifecycleConfig {
            mint_fee_percent: 0.0,
            ..Default::default()
        };

        // tranche_index 5 is out of bounds for weights vec -> weight defaults to 0
        // Only tranche 0 has a valid weight.
        // weighted_total = 1*1000 + 0*1000 = 1000
        // tranche 0 gets all sats, tranche at index 5 gets nothing.
        let issuances = vec![(0, 1_000u64), (5, 1_000u64)];
        let weights = vec![1u64];
        let results = config.calculate_weighted_ratios(1_000, &issuances, &weights);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].1, 1_000);
        assert!((results[0].0 - 1.0).abs() < 0.001);
        assert_eq!(results[1].1, 0);
        assert!((results[1].0 - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_weighted_ratios_large_weights() {
        let config = KeysetLifecycleConfig {
            mint_fee_percent: 0.0,
            ..Default::default()
        };

        // Large weights to verify u128 arithmetic doesn't overflow.
        // weight 1_000_000 * issuance 1_000_000_000 = 10^15, well within u128.
        let issuances = vec![(0, 1_000_000_000u64), (1, 1_000_000_000u64)];
        let weights = vec![1_000_000u64, 1_000_000u64];
        let results = config.calculate_weighted_ratios(2_000_000_000, &issuances, &weights);

        assert_eq!(results.len(), 2);
        // Equal weights and issuance -> equal split
        assert_eq!(results[0].1, 1_000_000_000);
        assert_eq!(results[1].1, 1_000_000_000);
    }

    #[test]
    fn test_weighted_ratios_zero_total_sats() {
        let config = KeysetLifecycleConfig::default();

        // No sats to distribute
        let issuances = vec![(0, 1_000u64), (1, 2_000u64)];
        let weights = vec![1u64, 1u64];
        let results = config.calculate_weighted_ratios(0, &issuances, &weights);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].1, 0);
        assert_eq!(results[1].1, 0);
        assert!((results[0].0 - 0.0).abs() < f64::EPSILON);
        assert!((results[1].0 - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_weighted_ratios_matches_calculate_ratio_single_tranche() {
        let config = KeysetLifecycleConfig::default(); // 2% fee

        // The weighted version with a single tranche should match calculate_ratio
        let total_sats = 5_000_000u64;
        let total_ehash = 2_500_000u64;

        let (expected_ratio, expected_available) = config.calculate_ratio(total_sats, total_ehash);

        let issuances = vec![(0, total_ehash)];
        let weights = vec![1u64];
        let results = config.calculate_weighted_ratios(total_sats, &issuances, &weights);

        assert_eq!(results[0].1, expected_available);
        assert!((results[0].0 - expected_ratio).abs() < 0.0001);
    }

    #[test]
    fn test_weighted_ratios_total_allocated_never_exceeds_available() {
        let config = KeysetLifecycleConfig::default(); // 2% fee

        // Verify invariant: sum of tranche_available <= available_sats
        let total_sats = 999_999u64;
        let available = config.calculate_available_sats(total_sats);
        let issuances = vec![(0, 333u64), (1, 777u64), (2, 111u64), (3, 999u64)];
        let weights = vec![7u64, 3u64, 11u64, 2u64];
        let results = config.calculate_weighted_ratios(total_sats, &issuances, &weights);

        let total_allocated: u64 = results.iter().map(|(_, sats)| sats).sum();
        assert!(
            total_allocated <= available,
            "allocated {} exceeds available {}",
            total_allocated,
            available
        );
    }

    /// Randomized check of the split's invariants (a fixed-seed LCG keeps it
    /// deterministic without a property-testing dependency).
    #[test]
    fn test_split_weighted_pool_random_invariants() {
        let mut seed: u64 = 0x5eed_1234_abcd_ef01;
        let mut next = move |bound: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % bound
        };

        for _ in 0..5_000 {
            let n = 1 + next(12) as usize;
            let weights: Vec<u64> = (0..5).map(|_| next(20_000)).collect();
            let issuances: Vec<(usize, u64)> = (0..n)
                .map(|_| {
                    // Zero issuance is common in practice (idle tranches).
                    let issued = if next(3) == 0 { 0 } else { next(1_000_000) };
                    (next(6) as usize, issued) // index 5 is out of bounds → weight 0
                })
                .collect();
            let available = next(5_000_000_000);

            let slices =
                KeysetLifecycleConfig::split_weighted_pool(available, &issuances, &weights);
            assert_eq!(slices.len(), issuances.len());

            let weighted_total: u128 = issuances
                .iter()
                .map(|(t, i)| weights.get(*t).copied().unwrap_or(0) as u128 * *i as u128)
                .sum();
            let allocated: u64 = slices.iter().map(|(_, sats)| *sats).sum();
            assert!(allocated <= available, "{allocated} > {available}");

            for ((t, issued), (ratio, sats)) in issuances.iter().zip(&slices) {
                let contribution = weights.get(*t).copied().unwrap_or(0) as u128 * *issued as u128;
                if *issued == 0 {
                    assert_eq!(*sats, 0, "no slice without issuance");
                    assert_eq!(*ratio, 0.0);
                }
                if weighted_total > 0 && contribution * available as u128 >= weighted_total {
                    assert!(*sats > 0, "a keyset owed at least one sat must get one");
                }
            }
        }
    }
}
