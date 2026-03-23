//! Ehash amount calculation from mining share difficulty ratio.
//!
//! This module implements the core formula for converting mining share
//! difficulty ratio into ehash token amounts.

use crate::config::MintConfig;

/// Calculate the ehash token amount for a given share.
///
/// # Formula
/// ```text
/// amount = difficulty_ratio * base_reward * multiplier
/// ```
///
/// Where:
/// - `difficulty_ratio` = share_difficulty / network_difficulty (pre-computed by JDC)
/// - `multiplier` = block_bonus_multiplier if a block was found, otherwise 1
///
/// # Arguments
/// * `difficulty_ratio` - Pre-computed ratio of share_difficulty / network_difficulty
/// * `block_found` - Whether this share found a valid block
/// * `config` - Mint configuration containing base_reward and block_bonus_multiplier
///
/// # Returns
/// The ehash token amount as u64. Minimum value is 1 ehash per valid share.
///
/// # Example
/// ```ignore
/// use ehash_mint::mint::amount::calculate_ehash_amount;
/// use ehash_mint::config::MintConfig;
///
/// let config = MintConfig::default();
/// // A share at 0.1% of network difficulty
/// let amount = calculate_ehash_amount(0.001, false, &config);
/// // With base_reward = 1_000_000, this gives: 0.001 * 1_000_000 = 1000 ehash
/// ```
pub fn calculate_ehash_amount(
    difficulty_ratio: f64,
    block_found: bool,
    config: &MintConfig,
) -> u64 {
    // Validate input
    if difficulty_ratio <= 0.0 {
        return 1; // Minimum 1 ehash for any valid share
    }

    // Apply base reward
    let base_amount = difficulty_ratio * (config.base_reward as f64);

    // Apply block bonus if applicable
    let amount = if block_found {
        base_amount * (config.block_bonus_multiplier as f64)
    } else {
        base_amount
    };

    // Ensure minimum of 1 ehash, convert to integer
    let amount_u64 = amount.round() as u64;
    amount_u64.max(1)
}

/// Calculate the ehash amount with explicit parameters (no config).
///
/// Useful for testing or when config values are already extracted.
pub fn calculate_ehash_amount_raw(
    difficulty_ratio: f64,
    block_found: bool,
    base_reward: u64,
    block_bonus_multiplier: u64,
) -> u64 {
    if difficulty_ratio <= 0.0 {
        return 1;
    }

    let base_amount = difficulty_ratio * (base_reward as f64);

    let amount = if block_found {
        base_amount * (block_bonus_multiplier as f64)
    } else {
        base_amount
    };

    let amount_u64 = amount.round() as u64;
    amount_u64.max(1)
}

/// Information about a calculated ehash amount for logging/debugging.
#[derive(Debug, Clone)]
pub struct AmountCalculation {
    /// The difficulty ratio used (share_difficulty / network_difficulty)
    pub difficulty_ratio: f64,
    /// Whether a block was found
    pub block_found: bool,
    /// The base amount before bonus
    pub base_amount: f64,
    /// The final calculated amount
    pub final_amount: u64,
}

impl AmountCalculation {
    /// Calculate and return detailed breakdown of the amount calculation.
    pub fn calculate(difficulty_ratio: f64, block_found: bool, config: &MintConfig) -> Self {
        let base_amount = if difficulty_ratio > 0.0 {
            difficulty_ratio * (config.base_reward as f64)
        } else {
            0.0
        };

        let amount = if block_found {
            base_amount * (config.block_bonus_multiplier as f64)
        } else {
            base_amount
        };

        let final_amount = (amount.round() as u64).max(1);

        Self {
            difficulty_ratio,
            block_found,
            base_amount,
            final_amount,
        }
    }
}

impl std::fmt::Display for AmountCalculation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "AmountCalculation(ratio={:.2e}, base={:.2}, block={}, final={})",
            self.difficulty_ratio, self.base_amount, self.block_found, self.final_amount,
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

    #[test]
    fn test_calculate_ehash_amount_basic() {
        let config = test_config();

        // 0.1% of network difficulty (ratio = 0.001) -> 1000 ehash
        let amount = calculate_ehash_amount(0.001, false, &config);
        assert_eq!(amount, 1000);
    }

    #[test]
    fn test_calculate_ehash_amount_at_network_difficulty() {
        let config = test_config();

        // Ratio of 1.0 (share at network difficulty) -> full base_reward
        let amount = calculate_ehash_amount(1.0, false, &config);
        assert_eq!(amount, 1_000_000);
    }

    #[test]
    fn test_calculate_ehash_amount_block_found() {
        let config = test_config();

        // 0.1% ratio + block found -> 100,000 ehash
        let amount = calculate_ehash_amount(0.001, true, &config);
        assert_eq!(amount, 100_000); // 1000 * 100
    }

    #[test]
    fn test_calculate_ehash_amount_very_low_ratio() {
        let config = test_config();

        // Very low ratio -> minimum 1 ehash
        let amount = calculate_ehash_amount(1e-12, false, &config);
        assert_eq!(amount, 1);
    }

    #[test]
    fn test_calculate_ehash_amount_zero_ratio() {
        let config = test_config();

        // Zero ratio -> minimum 1 ehash
        let amount = calculate_ehash_amount(0.0, false, &config);
        assert_eq!(amount, 1);
    }

    #[test]
    fn test_calculate_ehash_amount_negative_ratio() {
        let config = test_config();

        // Negative ratio -> minimum 1 ehash
        let amount = calculate_ehash_amount(-0.001, false, &config);
        assert_eq!(amount, 1);
    }

    #[test]
    fn test_amount_calculation_breakdown() {
        let config = test_config();
        let calc = AmountCalculation::calculate(0.001, false, &config);

        assert!((calc.difficulty_ratio - 0.001).abs() < 1e-10);
        assert!(!calc.block_found);
        assert!((calc.base_amount - 1000.0).abs() < 1e-10);
        assert_eq!(calc.final_amount, 1000);
    }

    #[test]
    fn test_amount_calculation_with_block() {
        let config = test_config();
        let calc = AmountCalculation::calculate(0.001, true, &config);

        assert!(calc.block_found);
        assert!((calc.base_amount - 1000.0).abs() < 1e-10);
        assert_eq!(calc.final_amount, 100_000); // 1000 * 100 bonus
    }

    #[test]
    fn test_calculate_raw() {
        let amount = calculate_ehash_amount_raw(0.001, false, 1_000_000, 100);
        assert_eq!(amount, 1000);

        let amount = calculate_ehash_amount_raw(0.001, true, 1_000_000, 100);
        assert_eq!(amount, 100_000);
    }
}
