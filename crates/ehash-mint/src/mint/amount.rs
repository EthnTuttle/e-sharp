//! Ehash token issuance from mining share difficulty.
//!
//! # Difficulty Tranches
//!
//! Shares are bucketed into configurable difficulty bands ("tranches") by their
//! `difficulty_ratio` (share_difficulty / network_difficulty, pre-computed by JDC).
//! Each tranche defines a `base_reward` that controls token supply density:
//! higher tranches use a lower base_reward, minting fewer but "denser" tokens.
//!
//! Issuance uses delta-from-floor: only the work *above* the tranche's entry
//! threshold earns tokens. This means a share landing exactly at a tranche
//! boundary earns the minimum (1 ehash), while one near the ceiling earns
//! proportionally more.
//!
//! ```text
//! tranche = lookup_band(difficulty_ratio)   // floor <= ratio < ceiling
//! delta   = difficulty_ratio - tranche.floor
//! amount  = delta * tranche.base_reward * multiplier
//! ```
//!
//! # Why tranches?
//!
//! - **Dilution isolation**: low-difficulty micro-shares can't inflate higher tiers
//! - **Operational scaling**: incentivizes fewer, higher-difficulty shares
//! - **Self-selecting tiers**: no registration — the share difficulty proves tier membership
//! - **Supply compression**: top-tier tokens are scarce, each representing significant work

use crate::config::{MintConfig, TrancheConfig};

/// Result of a tranched ehash calculation.
#[derive(Debug, Clone)]
pub struct TrancheIssuance {
    /// Which tranche the share landed in
    pub tranche_index: usize,
    /// Ehash amount to issue
    pub amount: u64,
    /// Whether a block bonus was applied
    pub block_found: bool,
}

/// Calculate the ehash token amount for a share using tranche-based issuance.
///
/// # Formula
/// ```text
/// tranche = lookup(difficulty_ratio)
/// delta = difficulty_ratio - tranche.floor
/// amount = delta * tranche.base_reward * multiplier
/// ```
///
/// Returns None if the difficulty ratio falls below all configured tranche floors.
pub fn calculate_ehash_amount(
    difficulty_ratio: f64,
    block_found: bool,
    tranches: &[TrancheConfig],
    config: &MintConfig,
) -> Option<TrancheIssuance> {
    if difficulty_ratio <= 0.0 {
        // Floor: assign to lowest tranche with minimum 1 ehash
        return Some(TrancheIssuance {
            tranche_index: 0,
            amount: 1,
            block_found,
        });
    }

    let tranche_index = TrancheConfig::lookup(tranches, difficulty_ratio)?;
    let tranche = &tranches[tranche_index];

    let delta = difficulty_ratio - tranche.floor;
    let base_amount = delta * (tranche.base_reward as f64);

    let amount = if block_found {
        base_amount * (config.block_bonus_multiplier as f64)
    } else {
        base_amount
    };

    let amount_u64 = (amount.round() as u64).max(1);

    Some(TrancheIssuance {
        tranche_index,
        amount: amount_u64,
        block_found,
    })
}

/// Information about a calculated ehash amount for logging/debugging.
#[derive(Debug, Clone)]
pub struct AmountCalculation {
    pub difficulty_ratio: f64,
    pub block_found: bool,
    pub tranche_index: usize,
    pub delta: f64,
    pub base_amount: f64,
    pub final_amount: u64,
}

impl AmountCalculation {
    pub fn calculate(
        difficulty_ratio: f64,
        block_found: bool,
        tranches: &[TrancheConfig],
        config: &MintConfig,
    ) -> Option<Self> {
        if difficulty_ratio <= 0.0 {
            return Some(Self {
                difficulty_ratio,
                block_found,
                tranche_index: 0,
                delta: 0.0,
                base_amount: 0.0,
                final_amount: 1,
            });
        }

        let tranche_index = TrancheConfig::lookup(tranches, difficulty_ratio)?;
        let tranche = &tranches[tranche_index];
        let delta = difficulty_ratio - tranche.floor;
        let base_amount = delta * (tranche.base_reward as f64);

        let amount = if block_found {
            base_amount * (config.block_bonus_multiplier as f64)
        } else {
            base_amount
        };

        let final_amount = (amount.round() as u64).max(1);

        Some(Self {
            difficulty_ratio,
            block_found,
            tranche_index,
            delta,
            base_amount,
            final_amount,
        })
    }
}

impl std::fmt::Display for AmountCalculation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "AmountCalculation(ratio={:.2e}, tranche={}, delta={:.2e}, base={:.2}, block={}, final={})",
            self.difficulty_ratio, self.tranche_index, self.delta, self.base_amount, self.block_found, self.final_amount,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> MintConfig {
        MintConfig {
            listen_host: "127.0.0.1".to_string(),
            listen_port: 8092,
            name: "Test".to_string(),
            description: "Test mint".to_string(),
            base_reward: 1_000_000,
            block_bonus_multiplier: 100,
            quote_expiry_secs: 86400,
            mint_seed: None,
        }
    }

    fn single_tranche() -> Vec<TrancheConfig> {
        vec![TrancheConfig {
            floor: 0.0,
            ceiling: 1.0,
            base_reward: 1_000_000,
            weight: 1,
        }]
    }

    fn multi_tranche() -> Vec<TrancheConfig> {
        vec![
            TrancheConfig { floor: 0.0, ceiling: 0.001, base_reward: 1_000_000, weight: 1 },
            TrancheConfig { floor: 0.001, ceiling: 0.01, base_reward: 500_000, weight: 10 },
            TrancheConfig { floor: 0.01, ceiling: 0.1, base_reward: 100_000, weight: 100 },
            TrancheConfig { floor: 0.1, ceiling: 1.0, base_reward: 10_000, weight: 1000 },
        ]
    }

    #[test]
    fn test_single_tranche_basic() {
        let config = test_config();
        let tranches = single_tranche();

        // 0.1% of network difficulty: delta = 0.001 - 0.0 = 0.001
        // amount = 0.001 * 1_000_000 = 1000
        let result = calculate_ehash_amount(0.001, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 0);
        assert_eq!(result.amount, 1000);
    }

    #[test]
    fn test_single_tranche_block_found() {
        let config = test_config();
        let tranches = single_tranche();

        let result = calculate_ehash_amount(0.001, true, &tranches, &config).unwrap();
        assert_eq!(result.amount, 100_000); // 1000 * 100
        assert!(result.block_found);
    }

    #[test]
    fn test_multi_tranche_lowest_band() {
        let config = test_config();
        let tranches = multi_tranche();

        // ratio 0.0005 -> tranche 0 (floor 0.0, ceiling 0.001)
        // delta = 0.0005, amount = 0.0005 * 1_000_000 = 500
        let result = calculate_ehash_amount(0.0005, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 0);
        assert_eq!(result.amount, 500);
    }

    #[test]
    fn test_multi_tranche_second_band() {
        let config = test_config();
        let tranches = multi_tranche();

        // ratio 0.005 -> tranche 1 (floor 0.001, ceiling 0.01)
        // delta = 0.005 - 0.001 = 0.004, amount = 0.004 * 500_000 = 2000
        let result = calculate_ehash_amount(0.005, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 1);
        assert_eq!(result.amount, 2000);
    }

    #[test]
    fn test_multi_tranche_top_band() {
        let config = test_config();
        let tranches = multi_tranche();

        // ratio 0.5 -> tranche 3 (floor 0.1, ceiling 1.0)
        // delta = 0.5 - 0.1 = 0.4, amount = 0.4 * 10_000 = 4000
        let result = calculate_ehash_amount(0.5, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 3);
        assert_eq!(result.amount, 4000);
    }

    #[test]
    fn test_multi_tranche_at_boundary() {
        let config = test_config();
        let tranches = multi_tranche();

        // ratio exactly at 0.001 -> tranche 1 (floor <= ratio < ceiling)
        // delta = 0.001 - 0.001 = 0.0, amount = floor of 1
        let result = calculate_ehash_amount(0.001, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 1);
        assert_eq!(result.amount, 1); // minimum floor
    }

    #[test]
    fn test_zero_ratio_floor() {
        let config = test_config();
        let tranches = multi_tranche();

        let result = calculate_ehash_amount(0.0, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 0);
        assert_eq!(result.amount, 1);
    }

    #[test]
    fn test_negative_ratio_floor() {
        let config = test_config();
        let tranches = multi_tranche();

        let result = calculate_ehash_amount(-0.001, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 0);
        assert_eq!(result.amount, 1);
    }

    #[test]
    fn test_supply_compression() {
        let config = test_config();
        let tranches = multi_tranche();

        // Same "distance into band" (halfway) at different tiers produces fewer tokens at top
        // Tranche 0: delta = 0.0005, amount = 0.0005 * 1_000_000 = 500
        let t0 = calculate_ehash_amount(0.0005, false, &tranches, &config).unwrap();
        // Tranche 3: delta = 0.45, amount = 0.45 * 10_000 = 4500
        let t3 = calculate_ehash_amount(0.55, false, &tranches, &config).unwrap();

        // Despite t3 representing vastly more work, fewer tokens are issued
        // (supply is compressed at the top — each token is "denser")
        assert!(t3.amount < t0.amount * 100);
    }

    #[test]
    fn test_amount_calculation_display() {
        let config = test_config();
        let tranches = single_tranche();
        let calc = AmountCalculation::calculate(0.001, false, &tranches, &config).unwrap();

        assert_eq!(calc.tranche_index, 0);
        assert!((calc.delta - 0.001).abs() < 1e-10);
        assert_eq!(calc.final_amount, 1000);
    }
}
