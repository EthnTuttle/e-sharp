//! Keyset lifecycle state machine.
//!
//! Each keyset progresses through: Active → Calculating → Melting → Expired,
//! with an Orphaned branch for reorged blocks. With difficulty tranches, N
//! keysets (one per tranche) are active simultaneously and rotate together.
//!
//! Payout triggers (block found, LN payment, or difficulty retarget) cause
//! rotation. The retarget trigger carries no sats — it exists solely to
//! prevent commingling shares from different network difficulty epochs.

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Unique identifier for a keyset (matches CDK's Id type).
pub type KeysetId = String;

/// Current state of a keyset in its lifecycle.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum KeysetState {
    /// Actively issuing tokens. Only one keyset should be ACTIVE at a time.
    Active,

    /// Computing payout ratio. Waiting for:
    /// - Block: 100 confirmations + coinbase query
    /// - LN: instant (already have liquidity)
    Calculating {
        /// What triggered this keyset to enter calculating state
        trigger: PayoutTrigger,
        /// Unix timestamp when calculating started
        started_at: u64,
        /// Block height when calculating started
        started_at_height: u64,
    },

    /// Block was orphaned. Tokens bucket with next confirmed block.
    Orphaned {
        /// Unix timestamp when orphan was detected
        orphaned_at: u64,
        /// The original block hash that was orphaned
        original_block_hash: [u8; 32],
    },

    /// Users can redeem tokens for sats at fixed ratio.
    Melting {
        /// Sats per ehash (fixed when entering this state)
        ehash_to_sat_ratio: f64,
        /// Total sats available for payout (after mint fee)
        available_sats: u64,
        /// Total ehash to be redeemed (this keyset + bucketed orphans)
        total_ehash: u64,
        /// Minimum melt amount in sats
        min_melt_sats: u64,
        /// Unix timestamp when MELTING started
        entered_at: u64,
        /// Block height when MELTING started (used for block-based expiry)
        entered_at_height: u64,
        /// Orphaned keysets sharing this payout
        bucketed_keysets: Vec<KeysetId>,
        /// Sats that have been paid out so far
        paid_out_sats: u64,
        /// Ehash that has been redeemed so far
        redeemed_ehash: u64,
    },

    /// Redemption window closed. Unredeemed tokens forfeited.
    Expired {
        /// Unix timestamp when keyset expired
        expired_at: u64,
        /// Ehash tokens that were not redeemed
        unredeemed_ehash: u64,
        /// Sats that were not claimed
        unredeemed_sats: u64,
    },
}

impl KeysetState {
    /// Check if this keyset is active (can issue new tokens).
    pub fn is_active(&self) -> bool {
        matches!(self, KeysetState::Active)
    }

    /// Check if this keyset is in calculating state.
    pub fn is_calculating(&self) -> bool {
        matches!(self, KeysetState::Calculating { .. })
    }

    /// Check if this keyset is orphaned.
    pub fn is_orphaned(&self) -> bool {
        matches!(self, KeysetState::Orphaned { .. })
    }

    /// Check if this keyset is melting (can redeem tokens).
    pub fn is_melting(&self) -> bool {
        matches!(self, KeysetState::Melting { .. })
    }

    /// Check if this keyset is expired.
    pub fn is_expired(&self) -> bool {
        matches!(self, KeysetState::Expired { .. })
    }

    /// Check if tokens from this keyset can be redeemed.
    pub fn can_redeem(&self) -> bool {
        self.is_melting()
    }

    /// Check if new tokens can be issued against this keyset.
    pub fn can_issue(&self) -> bool {
        self.is_active()
    }

    /// Get the state name for display.
    pub fn name(&self) -> &'static str {
        match self {
            KeysetState::Active => "active",
            KeysetState::Calculating { .. } => "calculating",
            KeysetState::Orphaned { .. } => "orphaned",
            KeysetState::Melting { .. } => "melting",
            KeysetState::Expired { .. } => "expired",
        }
    }
}

/// What triggered keyset rotation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PayoutTrigger {
    /// Block was found by the pool.
    BlockFound {
        /// Hash of the block that was found
        block_hash: [u8; 32],
        /// Previous block hash (chain tip when block was found)
        prev_hash: [u8; 32],
        /// Block height when the block was found
        found_at_height: u64,
    },

    /// Lightning payment was received.
    LnPayment {
        /// Payment hash of the LN payment
        payment_hash: [u8; 32],
        /// Amount received in sats
        amount_sats: u64,
    },

    /// Network difficulty retarget — epoch boundary, no new sats.
    ///
    /// When Bitcoin's difficulty adjusts (every 2016 blocks), the economic meaning
    /// of a given `difficulty_ratio` changes. Shares issued under different epochs
    /// must not share a keyset, so we rotate and bucket forward: the issued ehash
    /// combines with the next confirmed payout round's pool.
    DifficultyRetarget {
        /// Block height at which the retarget was detected
        retarget_height: u64,
        /// New network difficulty (for record-keeping)
        new_difficulty: f64,
    },

    /// One-time migration of a legacy `ehash` keyset to per-tranche units.
    ///
    /// Active keysets in the single legacy unit are retired when the mint
    /// switches to one unit per tranche. Like a retarget, there are no new
    /// sats: the keyset is bucket-forwarded into the next payout, where it is
    /// paid at its tranche weight.
    UnitMigration {
        /// Unix timestamp of the migration
        migrated_at: u64,
    },
}

impl PayoutTrigger {
    /// Check if this trigger is a block found event.
    pub fn is_block_found(&self) -> bool {
        matches!(self, PayoutTrigger::BlockFound { .. })
    }

    /// Check if this trigger is an LN payment.
    pub fn is_ln_payment(&self) -> bool {
        matches!(self, PayoutTrigger::LnPayment { .. })
    }

    /// Check if this trigger is a difficulty retarget.
    pub fn is_difficulty_retarget(&self) -> bool {
        matches!(self, PayoutTrigger::DifficultyRetarget { .. })
    }

    /// Check if this trigger is the legacy-unit migration.
    pub fn is_unit_migration(&self) -> bool {
        matches!(self, PayoutTrigger::UnitMigration { .. })
    }

    /// Get the payout amount for this trigger (if known).
    /// For LN payments, this is the payment amount.
    /// For block found, this will be determined after querying the coinbase.
    /// For difficulty retargets and unit migrations, there is no payout
    /// (bucket forward).
    pub fn known_amount_sats(&self) -> Option<u64> {
        match self {
            PayoutTrigger::LnPayment { amount_sats, .. } => Some(*amount_sats),
            PayoutTrigger::BlockFound { .. } => None,
            PayoutTrigger::DifficultyRetarget { .. } => Some(0),
            PayoutTrigger::UnitMigration { .. } => Some(0),
        }
    }
}

/// Complete lifecycle information for a keyset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeysetLifecycle {
    /// The keyset identifier (from CDK)
    pub keyset_id: KeysetId,

    /// Current state of the keyset
    pub state: KeysetState,

    /// Total ehash credited to this keyset at share time. Informational: the
    /// payout basis is the keyset's signed supply in CDK.
    pub total_issued_ehash: u64,

    /// Unix timestamp when this keyset was created
    pub created_at: u64,

    /// Difficulty tranche index this keyset belongs to.
    /// Indexes into the `Settings::tranches` config array.
    pub tranche_index: usize,

    /// Currency unit of the keyset: `ehash-t{tranche_index}`, or the legacy
    /// `ehash` for keysets created before per-tranche units.
    #[serde(default = "legacy_unit_name")]
    pub unit: String,

    /// Optional notes or metadata
    pub notes: Option<String>,
}

/// Name of the single currency unit used before per-tranche units.
pub const LEGACY_UNIT: &str = "ehash";

fn legacy_unit_name() -> String {
    LEGACY_UNIT.to_string()
}

impl KeysetLifecycle {
    /// Create a new active keyset lifecycle for a given tranche, in the
    /// tranche's unit (`ehash-t{tranche_index}`).
    pub fn new_active(keyset_id: KeysetId, tranche_index: usize) -> Self {
        Self {
            keyset_id,
            state: KeysetState::Active,
            total_issued_ehash: 0,
            created_at: current_timestamp(),
            tranche_index,
            unit: crate::mint::cdk_mint::tranche_unit_name(tranche_index),
            notes: None,
        }
    }

    /// Whether this keyset is in the legacy `ehash` unit.
    pub fn is_legacy_unit(&self) -> bool {
        self.unit == LEGACY_UNIT
    }

    /// Record tokens issued against this keyset.
    pub fn record_issued(&mut self, amount: u64) {
        self.total_issued_ehash = self.total_issued_ehash.saturating_add(amount);
    }

    /// Transition to calculating state for a block found event.
    pub fn transition_to_calculating_block(
        &mut self,
        block_hash: [u8; 32],
        prev_hash: [u8; 32],
        found_at_height: u64,
    ) -> Result<(), StateTransitionError> {
        if !self.state.is_active() {
            return Err(StateTransitionError::InvalidTransition {
                from: self.state.name().to_string(),
                to: "calculating".to_string(),
                reason: "Can only transition from Active to Calculating".to_string(),
            });
        }

        self.state = KeysetState::Calculating {
            trigger: PayoutTrigger::BlockFound {
                block_hash,
                prev_hash,
                found_at_height,
            },
            started_at: current_timestamp(),
            started_at_height: found_at_height,
        };

        Ok(())
    }

    /// Transition to calculating state for an LN payment.
    pub fn transition_to_calculating_ln(
        &mut self,
        payment_hash: [u8; 32],
        amount_sats: u64,
    ) -> Result<(), StateTransitionError> {
        if !self.state.is_active() {
            return Err(StateTransitionError::InvalidTransition {
                from: self.state.name().to_string(),
                to: "calculating".to_string(),
                reason: "Can only transition from Active to Calculating".to_string(),
            });
        }

        self.state = KeysetState::Calculating {
            trigger: PayoutTrigger::LnPayment {
                payment_hash,
                amount_sats,
            },
            started_at: current_timestamp(),
            started_at_height: 0, // Not relevant for LN payments
        };

        Ok(())
    }

    /// Transition to calculating state for a difficulty retarget event.
    pub fn transition_to_calculating_difficulty_retarget(
        &mut self,
        retarget_height: u64,
        new_difficulty: f64,
    ) -> Result<(), StateTransitionError> {
        if !self.state.is_active() {
            return Err(StateTransitionError::InvalidTransition {
                from: self.state.name().to_string(),
                to: "calculating".to_string(),
                reason: "Can only transition from Active to Calculating".to_string(),
            });
        }

        self.state = KeysetState::Calculating {
            trigger: PayoutTrigger::DifficultyRetarget {
                retarget_height,
                new_difficulty,
            },
            started_at: current_timestamp(),
            started_at_height: retarget_height,
        };

        Ok(())
    }

    /// Transition to calculating state for the legacy-unit migration.
    pub fn transition_to_calculating_unit_migration(
        &mut self,
    ) -> Result<(), StateTransitionError> {
        if !self.state.is_active() {
            return Err(StateTransitionError::InvalidTransition {
                from: self.state.name().to_string(),
                to: "calculating".to_string(),
                reason: "Can only transition from Active to Calculating".to_string(),
            });
        }

        let now = current_timestamp();
        self.state = KeysetState::Calculating {
            trigger: PayoutTrigger::UnitMigration { migrated_at: now },
            started_at: now,
            started_at_height: 0,
        };

        Ok(())
    }

    /// Transition to orphaned state.
    pub fn transition_to_orphaned(
        &mut self,
        original_block_hash: [u8; 32],
    ) -> Result<(), StateTransitionError> {
        // Can only orphan from calculating state with block trigger
        match &self.state {
            KeysetState::Calculating {
                trigger: PayoutTrigger::BlockFound { .. },
                ..
            } => {}
            _ => {
                return Err(StateTransitionError::InvalidTransition {
                    from: self.state.name().to_string(),
                    to: "orphaned".to_string(),
                    reason:
                        "Can only transition to Orphaned from Calculating with BlockFound trigger"
                            .to_string(),
                });
            }
        }

        self.state = KeysetState::Orphaned {
            orphaned_at: current_timestamp(),
            original_block_hash,
        };

        Ok(())
    }

    /// Transition to melting state.
    pub fn transition_to_melting(
        &mut self,
        ehash_to_sat_ratio: f64,
        available_sats: u64,
        total_ehash: u64,
        min_melt_sats: u64,
        bucketed_keysets: Vec<KeysetId>,
        entered_at_height: u64,
    ) -> Result<(), StateTransitionError> {
        // Can transition from Calculating or Orphaned
        match &self.state {
            KeysetState::Calculating { .. } | KeysetState::Orphaned { .. } => {}
            _ => {
                return Err(StateTransitionError::InvalidTransition {
                    from: self.state.name().to_string(),
                    to: "melting".to_string(),
                    reason: "Can only transition to Melting from Calculating or Orphaned"
                        .to_string(),
                });
            }
        }

        self.state = KeysetState::Melting {
            ehash_to_sat_ratio,
            available_sats,
            total_ehash,
            min_melt_sats,
            entered_at: current_timestamp(),
            entered_at_height,
            bucketed_keysets,
            paid_out_sats: 0,
            redeemed_ehash: 0,
        };

        Ok(())
    }

    /// Transition to expired state.
    pub fn transition_to_expired(&mut self) -> Result<(), StateTransitionError> {
        match &self.state {
            KeysetState::Melting {
                available_sats,
                total_ehash,
                paid_out_sats,
                redeemed_ehash,
                ..
            } => {
                let unredeemed_ehash = total_ehash.saturating_sub(*redeemed_ehash);
                let unredeemed_sats = available_sats.saturating_sub(*paid_out_sats);

                self.state = KeysetState::Expired {
                    expired_at: current_timestamp(),
                    unredeemed_ehash,
                    unredeemed_sats,
                };

                Ok(())
            }
            _ => Err(StateTransitionError::InvalidTransition {
                from: self.state.name().to_string(),
                to: "expired".to_string(),
                reason: "Can only transition to Expired from Melting".to_string(),
            }),
        }
    }

    /// Record a redemption (melt) from this keyset.
    pub fn record_redemption(
        &mut self,
        ehash_amount: u64,
        sat_amount: u64,
    ) -> Result<(), StateTransitionError> {
        match &mut self.state {
            KeysetState::Melting {
                paid_out_sats,
                redeemed_ehash,
                available_sats,
                ..
            } => {
                if sat_amount > available_sats.saturating_sub(*paid_out_sats) {
                    return Err(StateTransitionError::InsufficientLiquidity {
                        requested: sat_amount,
                        available: available_sats.saturating_sub(*paid_out_sats),
                    });
                }

                *paid_out_sats = paid_out_sats.saturating_add(sat_amount);
                *redeemed_ehash = redeemed_ehash.saturating_add(ehash_amount);

                Ok(())
            }
            _ => Err(StateTransitionError::InvalidTransition {
                from: self.state.name().to_string(),
                to: "melting".to_string(),
                reason: "Can only record redemption in Melting state".to_string(),
            }),
        }
    }

    /// Get remaining sats available for redemption.
    pub fn remaining_sats(&self) -> Option<u64> {
        match &self.state {
            KeysetState::Melting {
                available_sats,
                paid_out_sats,
                ..
            } => Some(available_sats.saturating_sub(*paid_out_sats)),
            _ => None,
        }
    }

    /// Get the ehash to sat ratio (if in melting state).
    pub fn ehash_to_sat_ratio(&self) -> Option<f64> {
        match &self.state {
            KeysetState::Melting {
                ehash_to_sat_ratio, ..
            } => Some(*ehash_to_sat_ratio),
            _ => None,
        }
    }
}

/// Errors that can occur during state transitions.
#[derive(Debug, Clone, thiserror::Error)]
pub enum StateTransitionError {
    #[error("Invalid state transition from {from} to {to}: {reason}")]
    InvalidTransition {
        from: String,
        to: String,
        reason: String,
    },

    #[error("Insufficient liquidity: requested {requested} sats, available {available} sats")]
    InsufficientLiquidity { requested: u64, available: u64 },
}

/// Get current Unix timestamp.
fn current_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("Time went backwards")
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_block_hash() -> [u8; 32] {
        [0x42; 32]
    }

    fn test_prev_hash() -> [u8; 32] {
        [0x41; 32]
    }

    fn test_payment_hash() -> [u8; 32] {
        [0x43; 32]
    }

    #[test]
    fn test_new_active_keyset() {
        let lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        assert!(lifecycle.state.is_active());
        assert_eq!(lifecycle.total_issued_ehash, 0);
    }

    #[test]
    fn test_record_issued() {
        let mut lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        lifecycle.record_issued(1000);
        assert_eq!(lifecycle.total_issued_ehash, 1000);
        lifecycle.record_issued(500);
        assert_eq!(lifecycle.total_issued_ehash, 1500);
    }

    #[test]
    fn test_transition_to_calculating_block() {
        let mut lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        lifecycle
            .transition_to_calculating_block(test_block_hash(), test_prev_hash(), 100)
            .unwrap();
        assert!(lifecycle.state.is_calculating());

        match &lifecycle.state {
            KeysetState::Calculating { trigger, .. } => {
                assert!(trigger.is_block_found());
            }
            _ => panic!("Expected Calculating state"),
        }
    }

    #[test]
    fn test_transition_to_calculating_ln() {
        let mut lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        lifecycle
            .transition_to_calculating_ln(test_payment_hash(), 1_000_000)
            .unwrap();
        assert!(lifecycle.state.is_calculating());

        match &lifecycle.state {
            KeysetState::Calculating { trigger, .. } => {
                assert!(trigger.is_ln_payment());
                assert_eq!(trigger.known_amount_sats(), Some(1_000_000));
            }
            _ => panic!("Expected Calculating state"),
        }
    }

    #[test]
    fn test_transition_to_orphaned() {
        let mut lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        lifecycle
            .transition_to_calculating_block(test_block_hash(), test_prev_hash(), 100)
            .unwrap();
        lifecycle.transition_to_orphaned(test_block_hash()).unwrap();
        assert!(lifecycle.state.is_orphaned());
    }

    #[test]
    fn test_cannot_orphan_from_active() {
        let mut lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        let result = lifecycle.transition_to_orphaned(test_block_hash());
        assert!(result.is_err());
    }

    #[test]
    fn test_transition_to_melting() {
        let mut lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        lifecycle.record_issued(1_000_000);
        lifecycle
            .transition_to_calculating_block(test_block_hash(), test_prev_hash(), 100)
            .unwrap();
        lifecycle
            .transition_to_melting(0.98, 980_000, 1_000_000, 1000, vec![], 200)
            .unwrap();

        assert!(lifecycle.state.is_melting());
        assert_eq!(lifecycle.ehash_to_sat_ratio(), Some(0.98));
        assert_eq!(lifecycle.remaining_sats(), Some(980_000));
    }

    #[test]
    fn test_record_redemption() {
        let mut lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        lifecycle.record_issued(1_000_000);
        lifecycle
            .transition_to_calculating_block(test_block_hash(), test_prev_hash(), 100)
            .unwrap();
        lifecycle
            .transition_to_melting(0.98, 980_000, 1_000_000, 1000, vec![], 200)
            .unwrap();

        // Redeem 100k ehash for 98k sats
        lifecycle.record_redemption(100_000, 98_000).unwrap();
        assert_eq!(lifecycle.remaining_sats(), Some(882_000));
    }

    #[test]
    fn test_insufficient_liquidity() {
        let mut lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        lifecycle.record_issued(1_000_000);
        lifecycle
            .transition_to_calculating_block(test_block_hash(), test_prev_hash(), 100)
            .unwrap();
        lifecycle
            .transition_to_melting(0.98, 980_000, 1_000_000, 1000, vec![], 200)
            .unwrap();

        // Try to redeem more than available
        let result = lifecycle.record_redemption(2_000_000, 1_960_000);
        assert!(matches!(
            result,
            Err(StateTransitionError::InsufficientLiquidity { .. })
        ));
    }

    #[test]
    fn test_transition_to_expired() {
        let mut lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        lifecycle.record_issued(1_000_000);
        lifecycle
            .transition_to_calculating_block(test_block_hash(), test_prev_hash(), 100)
            .unwrap();
        lifecycle
            .transition_to_melting(0.98, 980_000, 1_000_000, 1000, vec![], 200)
            .unwrap();

        // Redeem some
        lifecycle.record_redemption(100_000, 98_000).unwrap();

        // Expire
        lifecycle.transition_to_expired().unwrap();
        assert!(lifecycle.state.is_expired());

        match &lifecycle.state {
            KeysetState::Expired {
                unredeemed_ehash,
                unredeemed_sats,
                ..
            } => {
                assert_eq!(*unredeemed_ehash, 900_000);
                assert_eq!(*unredeemed_sats, 882_000);
            }
            _ => panic!("Expected Expired state"),
        }
    }
}
