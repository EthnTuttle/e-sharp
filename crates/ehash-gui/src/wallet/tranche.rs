//! Per-unit tranche balances for the wallet view.
//!
//! Each difficulty tranche is its own Cashu unit (`ehash-t{i}`); the
//! pre-2026-09 unit `ehash` is legacy and melt-only. A unit's proofs can sit
//! on several keysets at once (the live cohort plus older cohorts that are
//! Calculating or Melting), so the local balance of a unit is split by
//! lifecycle state here. Only Melting proofs have a sat value yet.

use ehash_cli::units::{ehash_unit_kind, tranche_index_of, UnitKind, UNKNOWN_UNIT};

use crate::channels::{KeysetBalance, KeysetLifecycle, TrancheConfig};

/// Local balance of one currency unit, summed over its keysets.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrancheBalance {
    /// `ehash-t{i}`, `ehash` (legacy) or `unknown`.
    pub unit: String,
    /// Tranche of a tranche unit.
    pub tranche_index: Option<usize>,
    /// Tier name from the mint's tranche config, or a fallback.
    pub tier_label: String,
    /// All proofs of the unit.
    pub total: u64,
    /// On the unit's Active keyset (can be split and sent freely).
    pub active: u64,
    /// On keysets waiting for their payout ratio.
    pub calculating: u64,
    /// On keysets in their melt window.
    pub melting: u64,
    /// On expired keysets (no longer redeemable).
    pub expired: u64,
    /// Sat value of the Melting proofs at their keysets' ratios.
    pub estimated_sats: u64,
}

impl TrancheBalance {
    /// The state to show for the unit: the most actionable one that holds
    /// a balance (Melting, then Calculating, then Active, then Expired).
    pub fn state(&self) -> KeysetLifecycle {
        if self.melting > 0 {
            KeysetLifecycle::Melting
        } else if self.calculating > 0 {
            KeysetLifecycle::Calculating
        } else if self.active > 0 || self.expired == 0 {
            KeysetLifecycle::Active
        } else {
            KeysetLifecycle::Expired
        }
    }
}

/// Groups keyset balances by unit. Tranche units come first in tranche
/// order, then legacy `ehash`, then anything unknown. Units with no local
/// balance are left out.
pub fn tranche_balances(
    keysets: &[KeysetBalance],
    config: Option<&TrancheConfig>,
) -> Vec<TrancheBalance> {
    let mut out: Vec<TrancheBalance> = Vec::new();
    for ks in keysets.iter().filter(|k| k.balance > 0) {
        let unit = if ks.unit.is_empty() {
            UNKNOWN_UNIT
        } else {
            ks.unit.as_str()
        };
        let idx = match out.iter().position(|t| t.unit == unit) {
            Some(i) => i,
            None => {
                out.push(TrancheBalance {
                    unit: unit.to_string(),
                    tranche_index: tranche_index_of(unit),
                    tier_label: tier_label(unit, config),
                    ..Default::default()
                });
                out.len() - 1
            }
        };
        let t = &mut out[idx];
        t.total += ks.balance;
        match ks.state {
            KeysetLifecycle::Active => t.active += ks.balance,
            KeysetLifecycle::Calculating => t.calculating += ks.balance,
            KeysetLifecycle::Melting => {
                t.melting += ks.balance;
                if let Some(ratio) = ks.ehash_to_sat_ratio {
                    t.estimated_sats += (ks.balance as f64 * ratio).floor() as u64;
                }
            }
            KeysetLifecycle::Expired => t.expired += ks.balance,
        }
    }
    out.sort_by_key(|t| (sort_rank(&t.unit), t.tranche_index));
    out
}

fn sort_rank(unit: &str) -> u8 {
    match ehash_unit_kind(unit) {
        Some(UnitKind::Tranche(_)) => 0,
        Some(UnitKind::Legacy) => 1,
        None => 2,
    }
}

fn tier_label(unit: &str, config: Option<&TrancheConfig>) -> String {
    match ehash_unit_kind(unit) {
        Some(UnitKind::Tranche(i)) => config
            .and_then(|c| c.tranches.iter().find(|t| t.index == i))
            .map(|t| t.tier_label.clone())
            .unwrap_or_else(|| format!("Tranche #{i}")),
        Some(UnitKind::Legacy) => "Legacy".to_string(),
        None => "Unknown".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channels::TrancheDisplay;

    fn ks(unit: &str, balance: u64, state: KeysetLifecycle, ratio: Option<f64>) -> KeysetBalance {
        KeysetBalance {
            keyset_id: format!("{unit}-{balance}"),
            unit: unit.to_string(),
            balance,
            state,
            tranche_index: tranche_index_of(unit).unwrap_or(0),
            ehash_to_sat_ratio: ratio,
        }
    }

    #[test]
    fn groups_by_unit_and_state() {
        let config = TrancheConfig {
            tranches: vec![TrancheDisplay {
                index: 1,
                tier_label: "Bronze".into(),
                difficulty_min: 0,
                difficulty_max: 0,
                payout_multiplier: 1.0,
            }],
            melting_expiry_blocks: 0,
        };
        let got = tranche_balances(
            &[
                ks("ehash", 5, KeysetLifecycle::Melting, Some(2.0)),
                ks("ehash-t1", 8, KeysetLifecycle::Active, None),
                ks("ehash-t1", 3, KeysetLifecycle::Melting, Some(0.5)),
                ks("ehash-t1", 2, KeysetLifecycle::Calculating, None),
                ks("ehash-t0", 4, KeysetLifecycle::Expired, None),
                ks("ehash-t2", 0, KeysetLifecycle::Melting, Some(1.0)),
                ks("", 1, KeysetLifecycle::Active, None),
            ],
            Some(&config),
        );
        let units: Vec<&str> = got.iter().map(|t| t.unit.as_str()).collect();
        assert_eq!(units, ["ehash-t0", "ehash-t1", "ehash", "unknown"]);

        let t1 = &got[1];
        assert_eq!(t1.tier_label, "Bronze");
        assert_eq!(
            (t1.total, t1.active, t1.calculating, t1.melting),
            (13, 8, 2, 3)
        );
        assert_eq!(t1.estimated_sats, 1);
        assert_eq!(t1.state(), KeysetLifecycle::Melting);

        assert_eq!(got[0].tier_label, "Tranche #0");
        assert_eq!(got[0].state(), KeysetLifecycle::Expired);
        assert_eq!(got[2].tier_label, "Legacy");
        assert_eq!(got[2].estimated_sats, 10);
        assert_eq!(got[3].tranche_index, None);
    }
}
