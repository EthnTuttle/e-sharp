//! Ehash token issuance from mining share difficulty.
//!
//! # Difficulty Tranches
//!
//! Shares are bucketed into configurable difficulty bands ("tranches") by their
//! `difficulty_ratio` (share_difficulty / network_difficulty, pre-computed by JDC).
//! Each tranche defines a `base_reward` — the maximum tokens a single share can
//! earn in that band. Higher tranches use lower base_reward, minting fewer but
//! "denser" tokens.
//!
//! Issuance uses normalized-delta: the share's position within its band is mapped
//! to [0.0, 1.0), then multiplied by base_reward. A share at the floor earns
//! minimum 1 ehash; a share near the ceiling earns ~base_reward.
//!
//! ```text
//! tranche    = lookup_band(difficulty_ratio)   // floor <= ratio < ceiling
//! normalized = (ratio - floor) / (ceiling - floor)
//! amount     = normalized * base_reward * multiplier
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
/// tranche    = lookup(difficulty_ratio)
/// normalized = (ratio - floor) / (ceiling - floor)
/// amount     = normalized * base_reward * multiplier
/// ```
///
/// Returns None if the difficulty ratio falls below all configured tranche floors
/// (these shares are routed to the SubFloorAccumulator instead).
pub fn calculate_ehash_amount(
    difficulty_ratio: f64,
    block_found: bool,
    tranches: &[TrancheConfig],
    config: &MintConfig,
) -> Option<TrancheIssuance> {
    if !difficulty_ratio.is_finite() || difficulty_ratio <= 0.0 {
        return None;
    }

    let tranche_index = TrancheConfig::lookup(tranches, difficulty_ratio)?;
    let tranche = &tranches[tranche_index];

    let band_width = tranche.ceiling - tranche.floor;
    // Clamp to [0.0, 1.0]: a ratio at/above the top ceiling is clamped into the
    // top tranche by lookup(), so its normalized position can exceed 1.0. Cap it
    // so a single share can never mint more than this tranche's base_reward.
    let normalized = ((difficulty_ratio - tranche.floor) / band_width).clamp(0.0, 1.0);
    let base_amount = normalized * (tranche.base_reward as f64);

    let amount = if block_found {
        base_amount * (config.block_bonus_multiplier as f64)
    } else {
        base_amount
    };

    // Saturating float→int cast (Rust `as` already saturates: NaN→0, +inf→u64::MAX);
    // inputs are clamped above so this stays within base_reward * bonus.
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
    pub normalized: f64,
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
            return None;
        }

        let tranche_index = TrancheConfig::lookup(tranches, difficulty_ratio)?;
        let tranche = &tranches[tranche_index];
        let band_width = tranche.ceiling - tranche.floor;
        // Clamp to [0.0, 1.0] — see calculate_ehash_amount for rationale.
        let normalized = ((difficulty_ratio - tranche.floor) / band_width).clamp(0.0, 1.0);
        let base_amount = normalized * (tranche.base_reward as f64);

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
            normalized,
            base_amount,
            final_amount,
        })
    }
}

impl std::fmt::Display for AmountCalculation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "AmountCalculation(ratio={:.2e}, tranche={}, normalized={:.4}, base={:.2}, block={}, final={})",
            self.difficulty_ratio, self.tranche_index, self.normalized, self.base_amount, self.block_found, self.final_amount,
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
            base_reward: 1_000,
            block_bonus_multiplier: 100,
            quote_expiry_secs: 86400,
            mint_seed: None,
        }
    }

    fn single_tranche() -> Vec<TrancheConfig> {
        vec![TrancheConfig {
            floor: 1e-10,
            ceiling: 1.0,
            base_reward: 100,
            weight: 1,
        }]
    }

    fn multi_tranche() -> Vec<TrancheConfig> {
        vec![
            TrancheConfig { floor: 1e-10, ceiling: 1e-7, base_reward: 100, weight: 1 },
            TrancheConfig { floor: 1e-7, ceiling: 1e-4, base_reward: 50, weight: 10 },
            TrancheConfig { floor: 1e-4, ceiling: 1e-1, base_reward: 25, weight: 100 },
            TrancheConfig { floor: 1e-1, ceiling: 1.0, base_reward: 10, weight: 1000 },
            TrancheConfig { floor: 1.0, ceiling: 10.0, base_reward: 5, weight: 10000 },
        ]
    }

    #[test]
    fn test_single_tranche_halfway() {
        let config = test_config();
        let tranches = single_tranche();

        // ratio 0.5 in band [1e-10, 1.0): normalized ≈ 0.5, amount = 0.5 * 100 = 50
        let result = calculate_ehash_amount(0.5, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 0);
        assert_eq!(result.amount, 50);
    }

    #[test]
    fn test_single_tranche_block_found() {
        let config = test_config();
        let tranches = single_tranche();

        // ratio 0.5: normalized ≈ 0.5, base = 50, block bonus = 50 * 100 = 5000
        let result = calculate_ehash_amount(0.5, true, &tranches, &config).unwrap();
        assert_eq!(result.amount, 5000);
        assert!(result.block_found);
    }

    #[test]
    fn test_multi_tranche_iron() {
        let config = test_config();
        let tranches = multi_tranche();

        // ratio 5e-8 in Iron [1e-10, 1e-7):
        // normalized = (5e-8 - 1e-10) / (1e-7 - 1e-10) ≈ 0.499
        // amount = 0.499 * 100 ≈ 50
        let result = calculate_ehash_amount(5e-8, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 0);
        assert!((result.amount as i64 - 50).abs() <= 1);
    }

    #[test]
    fn test_multi_tranche_bronze() {
        let config = test_config();
        let tranches = multi_tranche();

        // ratio 5e-5 in Bronze [1e-7, 1e-4):
        // normalized = (5e-5 - 1e-7) / (1e-4 - 1e-7) ≈ 0.499
        // amount = 0.499 * 50 ≈ 25
        let result = calculate_ehash_amount(5e-5, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 1);
        assert!((result.amount as i64 - 25).abs() <= 1);
    }

    #[test]
    fn test_multi_tranche_firstfruit() {
        let config = test_config();
        let tranches = multi_tranche();

        // ratio 5.0 in Firstfruit [1.0, 10.0):
        // normalized = (5.0 - 1.0) / (10.0 - 1.0) ≈ 0.444
        // amount = 0.444 * 5 ≈ 2
        let result = calculate_ehash_amount(5.0, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 4);
        assert_eq!(result.amount, 2);
    }

    #[test]
    fn test_at_boundary_earns_minimum() {
        let config = test_config();
        let tranches = multi_tranche();

        // ratio exactly at Bronze floor (1e-7): normalized = 0.0, amount = .max(1) = 1
        let result = calculate_ehash_amount(1e-7, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 1);
        assert_eq!(result.amount, 1);
    }

    #[test]
    fn test_below_all_floors_returns_none() {
        let config = test_config();
        let tranches = multi_tranche();

        // ratio 1e-12, below Iron floor (1e-10) → None (sub-floor)
        assert!(calculate_ehash_amount(1e-12, false, &tranches, &config).is_none());
    }

    #[test]
    fn test_zero_ratio_returns_none() {
        let config = test_config();
        let tranches = multi_tranche();

        assert!(calculate_ehash_amount(0.0, false, &tranches, &config).is_none());
    }

    #[test]
    fn test_negative_ratio_returns_none() {
        let config = test_config();
        let tranches = multi_tranche();

        assert!(calculate_ehash_amount(-0.001, false, &tranches, &config).is_none());
    }

    #[test]
    fn test_supply_compression() {
        let config = test_config();
        let tranches = multi_tranche();

        // Halfway through each band: normalized ≈ 0.5
        // Iron: 0.5 * 100 = 50
        let t0 = calculate_ehash_amount(5e-8, false, &tranches, &config).unwrap();
        // Firstfruit: 0.5 * 5 ≈ 2-3
        let t4 = calculate_ehash_amount(5.5, false, &tranches, &config).unwrap();

        // Higher tiers issue far fewer tokens per share
        assert!(t4.amount < t0.amount);
    }

    #[test]
    fn test_amount_calculation_display() {
        let config = test_config();
        let tranches = single_tranche();
        let calc = AmountCalculation::calculate(0.5, false, &tranches, &config).unwrap();

        assert_eq!(calc.tranche_index, 0);
        assert!((calc.normalized - 0.5).abs() < 0.01);
        assert_eq!(calc.final_amount, 50);
    }

    #[test]
    fn test_at_or_above_top_ceiling_clamped_to_top_tranche() {
        let config = test_config();
        let tranches = multi_tranche();

        // Top tranche is Firstfruit [1.0, 10.0), base_reward=5.
        // A ratio at/above the top ceiling must land in the TOP tranche (not
        // sub-floor / None) and mint at most base_reward (5), never more.
        for ratio in [10.0_f64, 50.0, 1e6] {
            let result = calculate_ehash_amount(ratio, false, &tranches, &config)
                .unwrap_or_else(|| panic!("ratio {ratio} must map to top tranche, not None"));
            assert_eq!(result.tranche_index, 4, "ratio {ratio} should be top tranche");
            assert!(
                result.amount <= 5,
                "ratio {ratio} minted {} > base_reward 5",
                result.amount
            );
        }
    }

    #[test]
    fn test_non_finite_ratio_returns_none() {
        let config = test_config();
        let tranches = multi_tranche();

        // +Infinity and NaN must not produce an issuance from the tranche path.
        assert!(calculate_ehash_amount(f64::INFINITY, false, &tranches, &config).is_none());
        assert!(calculate_ehash_amount(f64::NAN, false, &tranches, &config).is_none());
    }

    #[test]
    fn test_near_ceiling_earns_near_max() {
        let config = test_config();
        let tranches = multi_tranche();

        // ratio 9.9e-8 in Iron [1e-10, 1e-7):
        // normalized = (9.9e-8 - 1e-10) / (1e-7 - 1e-10) ≈ 0.99
        // amount = 0.99 * 100 ≈ 99
        let result = calculate_ehash_amount(9.9e-8, false, &tranches, &config).unwrap();
        assert_eq!(result.tranche_index, 0);
        assert!(result.amount >= 98 && result.amount <= 100);
    }
}
