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

    /// How long users have to melt tokens after keyset enters MELTING state.
    /// After this duration, unredeemed tokens are forfeited.
    #[serde(default = "default_melting_duration")]
    pub melting_duration_secs: u64,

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
}

impl Default for KeysetLifecycleConfig {
    fn default() -> Self {
        Self {
            coinbase_maturity_blocks: default_coinbase_maturity(),
            melting_duration_secs: default_melting_duration(),
            ln_liquidity_threshold_sats: default_ln_threshold(),
            mint_fee_percent: default_mint_fee(),
            default_min_melt_sats: default_min_melt(),
            state_check_interval_secs: default_check_interval(),
            mock_coinbase_sats: None,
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
}

fn default_coinbase_maturity() -> u64 {
    100 // Bitcoin consensus rule
}

fn default_melting_duration() -> u64 {
    1_209_600 // 2 weeks in seconds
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = KeysetLifecycleConfig::default();
        assert_eq!(config.coinbase_maturity_blocks, 100);
        assert_eq!(config.melting_duration_secs, 1_209_600);
        assert_eq!(config.ln_liquidity_threshold_sats, 1_000_000);
        assert!((config.mint_fee_percent - 2.0).abs() < f64::EPSILON);
        assert_eq!(config.default_min_melt_sats, 1000);
        assert_eq!(config.state_check_interval_secs, 60);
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
        let config = KeysetLifecycleConfig { mint_fee_percent: 0.0, ..Default::default() };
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
}
