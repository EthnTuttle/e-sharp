//! Tranche currency units and the keyset-to-unit map the wallet works from.
//!
//! Each difficulty tranche is its own Cashu unit, `ehash-t{i}`, with exactly
//! one active keyset. The pre-2026-09 unit `ehash` is legacy: its proofs can
//! only be melted. A stored proof's unit comes from its keyset, looked up
//! through the mint's `get_keysets` RPC (the store keeps only `keyset_id`).
//!
//! The mint refuses to swap proofs that are not on their unit's active
//! keyset, so only those are swapped for freshness. The rest stay stored
//! unswapped. Same rules as `ehash-cli/src/units.rs`.

use std::collections::{BTreeMap, HashMap};

use cashu::nuts::nut02::{Id as KeysetId, KeysetResponse};

use crate::error::Error;
use crate::proof_store::{now_secs, StoredProof};

/// The pre-2026-09 unit shared by every tranche (melt-only).
pub const LEGACY_UNIT: &str = "ehash";

/// Label for proofs whose keyset the mint does not list.
pub const UNKNOWN_UNIT: &str = "unknown";

/// Unit name of tranche `i`.
pub fn tranche_unit(index: usize) -> String {
    format!("ehash-t{index}")
}

/// What kind of ehash unit a unit string is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    /// `ehash-t{i}`.
    Tranche(usize),
    /// `ehash`.
    Legacy,
}

/// Classifies `unit`, or `None` if it is not an ehash unit. Only the
/// canonical spelling is accepted (`ehash-t3`, not `ehash-t03`), matching
/// the mint.
pub fn ehash_unit_kind(unit: &str) -> Option<UnitKind> {
    let unit = unit.to_ascii_lowercase();
    if unit == LEGACY_UNIT {
        return Some(UnitKind::Legacy);
    }
    let index: usize = unit.strip_prefix("ehash-t")?.parse().ok()?;
    (tranche_unit(index) == unit).then_some(UnitKind::Tranche(index))
}

/// Tranche index of a tranche unit.
pub fn tranche_index_of(unit: &str) -> Option<usize> {
    match ehash_unit_kind(unit)? {
        UnitKind::Tranche(i) => Some(i),
        UnitKind::Legacy => None,
    }
}

/// A keyset as the mint lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeysetEntry {
    pub id: KeysetId,
    /// Unit (lowercase).
    pub unit: String,
    /// CDK's active flag (the keyset signs new outputs).
    pub active: bool,
    /// Final expiry (unix seconds), if any.
    pub final_expiry: Option<u64>,
}

/// Keyset-to-(unit, active) map for one mint.
#[derive(Debug, Clone, Default)]
pub struct KeysetDirectory {
    entries: HashMap<String, KeysetEntry>,
    now: u64,
}

impl KeysetDirectory {
    /// Builds the map from a `get_keysets` result (NUT-02 `KeysetResponse`).
    pub fn from_json(value: serde_json::Value) -> Result<Self, Error> {
        let resp: KeysetResponse = serde_json::from_value(value)
            .map_err(|e| Error::Serialization(format!("Failed to parse keysets: {e}")))?;
        Ok(Self::from_entries(
            resp.keysets.into_iter().map(|k| KeysetEntry {
                id: k.id,
                unit: k.unit.to_string().to_ascii_lowercase(),
                active: k.active,
                final_expiry: k.final_expiry,
            }),
            now_secs(),
        ))
    }

    fn from_entries(entries: impl IntoIterator<Item = KeysetEntry>, now: u64) -> Self {
        Self {
            entries: entries.into_iter().map(|e| (e.id.to_string(), e)).collect(),
            now,
        }
    }

    /// Unit of keyset `id`.
    pub fn unit_of(&self, id: &str) -> Option<&str> {
        self.entries.get(id).map(|e| e.unit.as_str())
    }

    /// The keyset new outputs of `unit` go on: the unit's CDK-active,
    /// unexpired keyset. `None` for the legacy unit (its only active keyset
    /// is an expired tombstone) and for unknown units.
    pub fn active_keyset(&self, unit: &str) -> Option<KeysetId> {
        let unit = unit.to_ascii_lowercase();
        if !matches!(ehash_unit_kind(&unit), Some(UnitKind::Tranche(_))) {
            return None;
        }
        self.entries
            .values()
            .find(|e| e.unit == unit && e.active && e.final_expiry.is_none_or(|x| x >= self.now))
            .map(|e| e.id)
    }

    /// Whether proofs on keyset `id` can be swapped: `id` is the active
    /// keyset of its tranche unit.
    pub fn is_swappable(&self, id: &str) -> bool {
        self.unit_of(id)
            .and_then(|u| self.active_keyset(u))
            .is_some_and(|active| active.to_string() == id)
    }

    /// Balance per unit of `proofs`. Proofs on keysets the mint does not
    /// list are counted under [`UNKNOWN_UNIT`].
    pub fn unit_balances<'a>(
        &self,
        proofs: impl IntoIterator<Item = &'a StoredProof>,
    ) -> Vec<LocalUnitBalance> {
        let mut out: BTreeMap<&str, LocalUnitBalance> = BTreeMap::new();
        for p in proofs {
            let unit = self.unit_of(&p.keyset_id).unwrap_or(UNKNOWN_UNIT);
            let b = out.entry(unit).or_insert_with(|| LocalUnitBalance {
                unit: unit.to_string(),
                tranche_index: tranche_index_of(unit).map(|i| i as u32),
                total: 0,
                active: 0,
                unswapped: 0,
            });
            b.total += p.amount;
            if self.is_swappable(&p.keyset_id) {
                b.active += p.amount;
            }
            if !p.swapped {
                b.unswapped += p.amount;
            }
        }
        out.into_values().collect()
    }
}

/// Local balance of one unit.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LocalUnitBalance {
    /// `ehash-t{i}`, `ehash` (legacy) or `unknown`.
    pub unit: String,
    /// Tranche of a tranche unit.
    pub tranche_index: Option<u32>,
    /// All proofs of the unit.
    pub total: u64,
    /// Proofs on the unit's active keyset (these can be swapped).
    pub active: u64,
    /// Proofs not yet swapped for freshness (the sender can still spend
    /// them). Unswapped proofs off the active keyset stay unswapped.
    pub unswapped: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> KeysetId {
        KeysetId::from_bytes(&[0, n, 0, 0, 0, 0, 0, n]).unwrap()
    }

    fn entry(n: u8, unit: &str, active: bool, final_expiry: Option<u64>) -> KeysetEntry {
        KeysetEntry {
            id: id(n),
            unit: unit.to_string(),
            active,
            final_expiry,
        }
    }

    fn dir() -> KeysetDirectory {
        KeysetDirectory::from_entries(
            [
                entry(1, "ehash-t0", true, None),
                entry(2, "ehash-t0", false, None),
                entry(3, "ehash-t1", true, Some(2_000)),
                // Legacy tombstone: CDK-active but expired.
                entry(4, "ehash", true, Some(999)),
                entry(5, "sat", true, None),
            ],
            1_000,
        )
    }

    #[test]
    fn unit_kinds() {
        assert_eq!(ehash_unit_kind("ehash"), Some(UnitKind::Legacy));
        assert_eq!(ehash_unit_kind("ehash-t3"), Some(UnitKind::Tranche(3)));
        assert_eq!(ehash_unit_kind("EHASH-T3"), Some(UnitKind::Tranche(3)));
        assert_eq!(ehash_unit_kind("ehash-t03"), None);
        assert_eq!(ehash_unit_kind("sat"), None);
        assert_eq!(tranche_index_of("ehash"), None);
    }

    #[test]
    fn one_active_keyset_per_tranche_unit() {
        let d = dir();
        assert_eq!(d.active_keyset("ehash-t0"), Some(id(1)));
        assert_eq!(d.active_keyset("ehash-t1"), Some(id(3)));
        assert_eq!(d.active_keyset("ehash"), None);
        assert_eq!(d.active_keyset("sat"), None);
        assert!(d.is_swappable(&id(1).to_string()));
        assert!(!d.is_swappable(&id(2).to_string()));
        assert!(!d.is_swappable(&id(4).to_string()));
        assert!(!d.is_swappable("00ffffffffffffff"));
    }

    #[test]
    fn keyset_response_parses_units() {
        let d = KeysetDirectory::from_json(serde_json::json!({
            "keysets": [
                {"id": id(1).to_string(), "unit": "ehash-t2", "active": true, "input_fee_ppk": 0},
                {"id": id(2).to_string(), "unit": "ehash", "active": false, "input_fee_ppk": 0},
            ]
        }))
        .unwrap();
        assert_eq!(d.unit_of(&id(1).to_string()), Some("ehash-t2"));
        assert_eq!(d.unit_of(&id(2).to_string()), Some("ehash"));
        assert_eq!(d.active_keyset("ehash-t2"), Some(id(1)));
    }

    #[test]
    fn balances_group_by_unit() {
        let p = |n: u8, amount: u64, swapped: bool| StoredProof {
            amount,
            keyset_id: id(n).to_string(),
            secret: format!("{n}-{amount}"),
            c: "c".into(),
            mint_url: "m".into(),
            swapped,
        };
        let proofs = [
            p(1, 4, true),
            p(1, 8, false),
            p(2, 2, false),
            p(4, 16, true),
            p(9, 1, false),
        ];
        let b = dir().unit_balances(&proofs);
        let get = |u: &str| b.iter().find(|x| x.unit == u).cloned().unwrap();
        assert_eq!(
            get("ehash-t0"),
            LocalUnitBalance {
                unit: "ehash-t0".into(),
                tranche_index: Some(0),
                total: 14,
                active: 12,
                unswapped: 10,
            }
        );
        assert_eq!(get("ehash").total, 16);
        assert_eq!(get("ehash").active, 0);
        assert_eq!(get("ehash").tranche_index, None);
        assert_eq!(get(UNKNOWN_UNIT).total, 1);
    }
}
