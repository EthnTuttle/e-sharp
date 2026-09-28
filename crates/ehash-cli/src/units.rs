//! Tranche currency units and the keyset-to-unit map wallets work from.
//!
//! Each difficulty tranche is its own Cashu unit, `ehash-t{i}`, with exactly
//! one active keyset. The pre-2026-09 unit `ehash` is legacy: its proofs can
//! only be melted. A proof's unit comes from its keyset, looked up through
//! the mint's `/v1/keysets`.
//!
//! Wallet rules built on this map:
//! - Mint each quote on the active keyset of `quote.unit`.
//! - A send is single-unit. Only proofs on the unit's active keyset may be
//!   swapped (split); other proofs go out as exact denominations, because
//!   the mint refuses to swap them.
//! - Receive swaps only proofs on their unit's active keyset and stores the
//!   rest unswapped.

use std::collections::{BTreeMap, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use cashu::nuts::nut02::Id as KeysetId;
use cashu::nuts::CurrencyUnit;
use reqwest::Client;

use crate::mint::{KeysetsResponse, StoredProof};

/// The pre-2026-09 unit shared by every tranche (melt-only).
pub const LEGACY_UNIT: &str = "ehash";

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

/// Parses a user-supplied unit: `ehash-t2`, `t2`, `2` or `ehash`.
pub fn parse_unit_arg(arg: &str) -> Result<String> {
    let arg = arg.trim().to_ascii_lowercase();
    let candidate = if let Ok(i) = arg.parse::<usize>() {
        tranche_unit(i)
    } else if let Some(rest) = arg.strip_prefix('t').filter(|r| r.parse::<usize>().is_ok()) {
        tranche_unit(rest.parse().expect("checked above"))
    } else {
        arg.clone()
    };
    ehash_unit_kind(&candidate)
        .map(|_| candidate)
        .with_context(|| {
            format!(
                "'{}' is not an ehash unit (use ehash-t<N> or a tranche number)",
                arg
            )
        })
}

/// A keyset as the mint lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeysetEntry {
    /// Keyset ID.
    pub id: KeysetId,
    /// Unit (lowercase).
    pub unit: String,
    /// CDK's active flag (the keyset signs new outputs).
    pub active: bool,
    /// Final expiry (unix seconds), if any.
    pub final_expiry: Option<u64>,
}

impl KeysetEntry {
    fn expired_at(&self, now: u64) -> bool {
        self.final_expiry.is_some_and(|e| e < now)
    }
}

/// Keyset-to-unit map for one mint.
#[derive(Debug, Clone, Default)]
pub struct KeysetDirectory {
    entries: HashMap<String, KeysetEntry>,
    now: u64,
}

impl KeysetDirectory {
    /// Builds the map from a `/v1/keysets` response. Non-ehash units (e.g.
    /// `sat`) are kept, so their proofs are not mistaken for unknown ones.
    pub fn from_response(resp: &KeysetsResponse) -> Result<Self> {
        let mut entries = HashMap::new();
        for k in &resp.keysets {
            let id: KeysetId =
                k.id.parse()
                    .with_context(|| format!("Invalid keyset ID {}", k.id))?;
            entries.insert(
                id.to_string(),
                KeysetEntry {
                    id,
                    unit: k.unit.to_ascii_lowercase(),
                    active: k.active,
                    final_expiry: k.final_expiry,
                },
            );
        }
        Ok(Self {
            entries,
            now: unix_now(),
        })
    }

    /// Fetches `/v1/keysets` from `base_url`.
    pub async fn fetch(client: &Client, base_url: &str) -> Result<Self> {
        let url = format!("{}/v1/keysets", base_url.trim_end_matches('/'));
        let resp: KeysetsResponse = client
            .get(&url)
            .send()
            .await
            .context("Failed to connect to mint")?
            .json()
            .await
            .context("Failed to parse keysets response")?;
        Self::from_response(&resp)
    }

    /// The keyset with `id`, if the mint lists it.
    pub fn get(&self, id: &str) -> Option<&KeysetEntry> {
        self.entries.get(id)
    }

    /// Unit of keyset `id`.
    pub fn unit_of(&self, id: &str) -> Option<&str> {
        self.get(id).map(|e| e.unit.as_str())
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
            .find(|e| e.unit == unit && e.active && !e.expired_at(self.now))
            .map(|e| e.id)
    }

    /// Whether proofs on keyset `id` can be swapped: `id` is the active
    /// keyset of its tranche unit.
    pub fn is_swappable(&self, id: &str) -> bool {
        self.unit_of(id)
            .and_then(|u| self.active_keyset(u))
            .is_some_and(|active| active.to_string() == id)
    }

    /// All keysets of ehash units (tranche and legacy), for NUT-09 restore
    /// and recovery.
    pub fn ehash_keysets(&self) -> impl Iterator<Item = &KeysetEntry> {
        self.entries
            .values()
            .filter(|e| ehash_unit_kind(&e.unit).is_some())
    }

    /// Keyset infos with their real units, for [`cashu::Token::proofs`].
    pub fn keyset_infos(&self) -> Vec<cashu::KeySetInfo> {
        self.entries
            .values()
            .map(|e| cashu::KeySetInfo {
                id: e.id,
                unit: CurrencyUnit::custom(e.unit.clone()),
                active: e.active,
                input_fee_ppk: 0,
                final_expiry: e.final_expiry,
            })
            .collect()
    }

    /// Balance per unit of `proofs`. Proofs on keysets the mint does not
    /// list are counted under `"unknown"`.
    pub fn unit_balances<'a>(
        &self,
        proofs: impl IntoIterator<Item = &'a StoredProof>,
    ) -> BTreeMap<String, UnitBalance> {
        let mut out: BTreeMap<String, UnitBalance> = BTreeMap::new();
        for p in proofs {
            let unit = self.unit_of(&p.keyset_id).unwrap_or(UNKNOWN_UNIT);
            let b = out.entry(unit.to_string()).or_default();
            b.total += p.amount;
            if self.is_swappable(&p.keyset_id) {
                b.active += p.amount;
            }
        }
        out
    }
}

/// Label for proofs whose keyset the mint does not list.
pub const UNKNOWN_UNIT: &str = "unknown";

/// Balance of one unit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnitBalance {
    /// All proofs of the unit.
    pub total: u64,
    /// Proofs on the unit's active keyset (these can be split).
    pub active: u64,
}

/// Picks the unit of a send: the requested one, or the only unit with a
/// balance. Several funded units without a request is an error listing
/// them, since a token carries one unit.
pub fn resolve_send_unit(
    requested: Option<&str>,
    balances: &BTreeMap<String, UnitBalance>,
) -> Result<String> {
    if let Some(unit) = requested {
        return parse_unit_arg(unit);
    }
    let funded: Vec<(&String, &UnitBalance)> = balances
        .iter()
        .filter(|(u, b)| b.total > 0 && ehash_unit_kind(u).is_some())
        .collect();
    match funded.as_slice() {
        [(unit, _)] => Ok((*unit).clone()),
        [] => anyhow::bail!("No ehash balance to send"),
        many => {
            let list: Vec<String> = many
                .iter()
                .map(|(u, b)| format!("{} ({} ehash)", u, b.total))
                .collect();
            anyhow::bail!(
                "The wallet holds several units; choose one with --unit: {}",
                list.join(", ")
            )
        }
    }
}

/// How a single-unit send is funded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendPlan {
    /// These proofs add up to the amount exactly and go out as they are.
    Exact(Vec<usize>),
    /// These proofs (all on the unit's active keyset) total more than the
    /// amount and are split by a swap on `keyset_id`.
    Swap {
        /// Indices into the proof list.
        inputs: Vec<usize>,
        /// Their total.
        total: u64,
        /// The unit's active keyset.
        keyset_id: KeysetId,
    },
}

/// Plans a send of `amount` in `unit` from `proofs` (indices refer to it).
///
/// Prefers an exact subset of all the unit's proofs (no swap, so non-active
/// proofs can go too). Otherwise it splits active-keyset proofs, because the
/// mint refuses a swap of any other keyset.
pub fn plan_send(
    proofs: &[&StoredProof],
    dir: &KeysetDirectory,
    unit: &str,
    amount: u64,
) -> Result<SendPlan> {
    if amount == 0 {
        anyhow::bail!("Amount must be greater than zero");
    }
    let unit = unit.to_ascii_lowercase();
    let of_unit: Vec<(usize, u64)> = proofs
        .iter()
        .enumerate()
        .filter(|(_, p)| dir.unit_of(&p.keyset_id) == Some(unit.as_str()))
        .map(|(i, p)| (i, p.amount))
        .collect();
    let unit_total: u64 = of_unit.iter().map(|(_, a)| a).sum();
    if unit_total < amount {
        anyhow::bail!(
            "Insufficient {} balance: have {} ehash, need {} ehash",
            unit,
            unit_total,
            amount
        );
    }

    if let Some(exact) = exact_subset(&of_unit, amount) {
        return Ok(SendPlan::Exact(exact));
    }

    let active: Vec<(usize, u64)> = of_unit
        .iter()
        .copied()
        .filter(|(i, _)| dir.is_swappable(&proofs[*i].keyset_id))
        .collect();
    let active_total: u64 = active.iter().map(|(_, a)| a).sum();
    let keyset_id = dir.active_keyset(&unit);
    match keyset_id {
        Some(keyset_id) if active_total >= amount => {
            let mut sorted = active;
            sorted.sort_by(|a, b| b.1.cmp(&a.1));
            let mut inputs = Vec::new();
            let mut total = 0u64;
            for (i, a) in sorted {
                if total >= amount {
                    break;
                }
                inputs.push(i);
                total += a;
            }
            Ok(SendPlan::Swap {
                inputs,
                total,
                keyset_id,
            })
        }
        _ => anyhow::bail!(
            "Cannot send {} {}: {} ehash of it is on its active keyset and can be split, \
             the other {} ehash is on inactive keysets and can only be sent in exact \
             denominations, and no exact combination makes {}",
            amount,
            unit,
            active_total,
            unit_total - active_total,
            amount
        ),
    }
}

/// An exact subset of `(index, amount)` summing to `target` (returning the
/// indices), if one exists.
///
/// Denominations are powers of two, so largest-first greedy over the
/// sorted amounts finds a subset whenever one exists in the common case;
/// a bounded subset-sum search covers the rest.
pub(crate) fn exact_subset(items: &[(usize, u64)], target: u64) -> Option<Vec<usize>> {
    let mut sorted = items.to_vec();
    sorted.sort_by(|a, b| b.1.cmp(&a.1));
    let mut picked = Vec::new();
    let mut remaining = target;
    for (i, a) in &sorted {
        if *a <= remaining {
            picked.push(*i);
            remaining -= a;
            if remaining == 0 {
                return Some(picked);
            }
        }
    }
    // Depth-first search with a node budget, for non-power-of-two mixes.
    let mut budget = 100_000usize;
    let mut stack = Vec::new();
    if dfs(&sorted, 0, target, &mut stack, &mut budget) {
        return Some(stack);
    }
    None
}

fn dfs(
    items: &[(usize, u64)],
    start: usize,
    remaining: u64,
    stack: &mut Vec<usize>,
    budget: &mut usize,
) -> bool {
    if remaining == 0 {
        return true;
    }
    for j in start..items.len() {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        let (i, a) = items[j];
        if a > remaining {
            continue;
        }
        stack.push(i);
        if dfs(items, j + 1, remaining - a, stack, budget) {
            return true;
        }
        stack.pop();
    }
    false
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mint::KeysetInfo;

    // Real v1 keyset ids (hex, 16 chars).
    const T0_OLD: &str = "00a1b2c3d4e5f601";
    const T0_NEW: &str = "00a1b2c3d4e5f602";
    const T1_NEW: &str = "00a1b2c3d4e5f603";
    const LEGACY: &str = "00a1b2c3d4e5f604";
    const TOMB: &str = "00a1b2c3d4e5f605";

    fn dir() -> KeysetDirectory {
        let ks = |id: &str, unit: &str, active: bool, final_expiry: Option<u64>| KeysetInfo {
            id: id.into(),
            unit: unit.into(),
            active,
            final_expiry,
        };
        KeysetDirectory::from_response(&KeysetsResponse {
            keysets: vec![
                ks(T0_OLD, "ehash-t0", false, None),
                ks(T0_NEW, "ehash-t0", true, None),
                ks(T1_NEW, "ehash-t1", true, None),
                ks(LEGACY, "ehash", false, None),
                ks(TOMB, "ehash", true, Some(1)),
            ],
        })
        .unwrap()
    }

    fn proof(keyset: &str, amount: u64, secret: &str) -> StoredProof {
        StoredProof {
            amount,
            keyset_id: keyset.into(),
            secret: secret.into(),
            c: "02".into(),
            mint_url: "m".into(),
        }
    }

    #[test]
    fn unit_kinds() {
        assert_eq!(ehash_unit_kind("ehash"), Some(UnitKind::Legacy));
        assert_eq!(ehash_unit_kind("ehash-t4"), Some(UnitKind::Tranche(4)));
        assert_eq!(ehash_unit_kind("EHASH-T12"), Some(UnitKind::Tranche(12)));
        assert_eq!(ehash_unit_kind("ehash-t04"), None);
        assert_eq!(ehash_unit_kind("sat"), None);
        assert_eq!(parse_unit_arg("t3").unwrap(), "ehash-t3");
        assert_eq!(parse_unit_arg("3").unwrap(), "ehash-t3");
        assert_eq!(parse_unit_arg("ehash-t3").unwrap(), "ehash-t3");
        assert_eq!(parse_unit_arg("ehash").unwrap(), "ehash");
        assert!(parse_unit_arg("sat").is_err());
    }

    #[test]
    fn active_keyset_per_unit_and_legacy_tombstone() {
        let d = dir();
        assert_eq!(d.active_keyset("ehash-t0").unwrap().to_string(), T0_NEW);
        assert_eq!(d.active_keyset("ehash-t1").unwrap().to_string(), T1_NEW);
        // The legacy unit's CDK-active keyset is an expired tombstone.
        assert_eq!(d.active_keyset("ehash"), None);
        assert!(d.is_swappable(T0_NEW));
        assert!(!d.is_swappable(T0_OLD));
        assert!(!d.is_swappable(LEGACY));
        assert!(!d.is_swappable(TOMB));
        assert!(!d.is_swappable("00ffffffffffffff"));
    }

    #[test]
    fn balances_group_by_unit() {
        let d = dir();
        let proofs = [
            proof(T0_OLD, 4, "a"),
            proof(T0_NEW, 8, "b"),
            proof(T1_NEW, 2, "c"),
            proof(LEGACY, 1, "d"),
            proof("00ffffffffffffff", 16, "e"),
        ];
        let b = d.unit_balances(&proofs);
        assert_eq!(
            b["ehash-t0"],
            UnitBalance {
                total: 12,
                active: 8
            }
        );
        assert_eq!(
            b["ehash-t1"],
            UnitBalance {
                total: 2,
                active: 2
            }
        );
        assert_eq!(
            b["ehash"],
            UnitBalance {
                total: 1,
                active: 0
            }
        );
        assert_eq!(b[UNKNOWN_UNIT].total, 16);

        assert!(resolve_send_unit(None, &b).is_err());
        assert_eq!(resolve_send_unit(Some("t1"), &b).unwrap(), "ehash-t1");
        let only_t1: BTreeMap<_, _> = b.into_iter().filter(|(u, _)| u == "ehash-t1").collect();
        assert_eq!(resolve_send_unit(None, &only_t1).unwrap(), "ehash-t1");
    }

    #[test]
    fn send_plan_rules() {
        let d = dir();
        let owned = [
            proof(T0_OLD, 4, "a"),
            proof(T0_OLD, 1, "b"),
            proof(T0_NEW, 8, "c"),
            proof(T1_NEW, 2, "d"),
        ];
        let proofs: Vec<&StoredProof> = owned.iter().collect();

        // Exact from a mix of active and inactive keysets of one unit.
        match plan_send(&proofs, &d, "ehash-t0", 5).unwrap() {
            SendPlan::Exact(mut idx) => {
                idx.sort();
                assert_eq!(idx, vec![0, 1]);
            }
            p => panic!("expected exact, got {p:?}"),
        }
        // Not exact: only the active proof is split.
        match plan_send(&proofs, &d, "ehash-t0", 6).unwrap() {
            SendPlan::Swap {
                inputs,
                total,
                keyset_id,
            } => {
                assert_eq!(inputs, vec![2]);
                assert_eq!(total, 8);
                assert_eq!(keyset_id.to_string(), T0_NEW);
            }
            p => panic!("expected swap, got {p:?}"),
        }
        // 3 needs a split, and the inactive proofs cannot be split.
        let only_old: Vec<&StoredProof> = owned[..2].iter().collect();
        assert!(plan_send(&only_old, &d, "ehash-t0", 3).is_err());
        // Never crosses units.
        assert!(plan_send(&proofs, &d, "ehash-t1", 3).is_err());
        assert_eq!(
            plan_send(&proofs, &d, "ehash-t1", 2).unwrap(),
            SendPlan::Exact(vec![3])
        );
    }

    #[test]
    fn exact_subset_beyond_greedy() {
        // Greedy takes 6 then fails on 2; 4+4 works.
        let items = [(0, 6), (1, 4), (2, 4)];
        let mut got = exact_subset(&items, 8).unwrap();
        got.sort();
        assert_eq!(got, vec![1, 2]);
        assert_eq!(exact_subset(&items, 3), None);
    }
}
