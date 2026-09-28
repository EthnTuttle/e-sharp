use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiningStatus {
    pub is_mining: bool,
    pub hashrate: f64,
    pub shares_submitted: u64,
    pub shares_accepted: u64,
    pub uptime_secs: u64,
    pub upstream: Option<String>,
    pub mode: String,
    pub active_channels: u32,
}

/// Mining status result exported to mobile via UniFFI.
#[derive(Debug, Clone, uniffi::Record)]
pub struct MiningStatusResult {
    pub is_mining: bool,
    pub hashrate: f64,
    pub shares_submitted: u64,
    pub shares_accepted: u64,
    pub uptime_secs: u64,
    pub upstream: String,
    pub mode: String,
    pub active_channels: u32,
}

impl From<MiningStatus> for MiningStatusResult {
    fn from(s: MiningStatus) -> Self {
        Self {
            is_mining: s.is_mining,
            hashrate: s.hashrate,
            shares_submitted: s.shares_submitted,
            shares_accepted: s.shares_accepted,
            uptime_secs: s.uptime_secs,
            upstream: s.upstream.unwrap_or_default(),
            mode: s.mode,
            active_channels: s.active_channels,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct TokenBalance {
    pub total_ehash: u64,
    /// One entry per keyset that still carries value.
    pub tranches: Vec<TrancheBalance>,
    pub estimated_sats: u64,
    /// `tranches` summed per currency unit, ordered by tranche with legacy
    /// `ehash` last.
    #[serde(default)]
    pub units: Vec<UnitBalance>,
}

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct TrancheBalance {
    pub tranche_index: u32,
    /// Cashu currency unit of the keyset (`ehash-t{i}`, or legacy `ehash`).
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub keyset_id: String,
    pub ehash: u64,
    pub keyset_state: KeysetStateInfo,
    pub estimated_sats: u64,
}

/// Balance of one currency unit across its keysets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct UnitBalance {
    pub unit: String,
    /// Tranche of a tranche unit; `None` for legacy `ehash`.
    pub tranche_index: Option<u32>,
    pub ehash: u64,
    pub estimated_sats: u64,
    /// Keysets of the unit that are in their melt window.
    pub melting_keysets: u32,
}

impl TokenBalance {
    /// Sums `tranches` per unit.
    pub fn group_units(tranches: &[TrancheBalance]) -> Vec<UnitBalance> {
        let mut units: Vec<UnitBalance> = Vec::new();
        for t in tranches {
            let unit = if t.unit.is_empty() {
                crate::units::LEGACY_UNIT
            } else {
                t.unit.as_str()
            };
            let idx = match units.iter().position(|u| u.unit == unit) {
                Some(i) => i,
                None => {
                    units.push(UnitBalance {
                        unit: unit.to_string(),
                        tranche_index: crate::units::tranche_index_of(unit).map(|i| i as u32),
                        ehash: 0,
                        estimated_sats: 0,
                        melting_keysets: 0,
                    });
                    units.len() - 1
                }
            };
            let u = &mut units[idx];
            u.ehash += t.ehash;
            u.estimated_sats += t.estimated_sats;
            if matches!(t.keyset_state, KeysetStateInfo::Melting { .. }) {
                u.melting_keysets += 1;
            }
        }
        units.sort_by_key(|u| (u.tranche_index.is_none(), u.tranche_index, u.unit.clone()));
        units
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Enum)]
pub enum KeysetStateInfo {
    Active,
    Calculating { started_at_height: u64 },
    Melting { ehash_to_sat_ratio: f64, expires_at_height: u64 },
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairRequest {
    pub pair_token: String,
    pub phone_node_id: String,
    pub hpub: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairAck {
    pub daemon_name: String,
    pub status: MiningStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TokenEvent {
    NewTokens {
        ehash_amount: u64,
        tranche_index: usize,
        #[serde(default)]
        unit: String,
    },
    KeysetStateChanged { keyset_id: String, new_state: KeysetStateInfo },
    MeltComplete { sat_amount: u64, payment_hash: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeltRequest {
    pub ehash_amount: u64,
    pub keyset_id: Option<String>,
    pub bolt11: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct MeltResult {
    pub sat_amount: u64,
    pub payment_preimage: Option<String>,
}

// --- From conversions: ehash_iroh types -> mobile-core types ---

impl From<ehash_iroh::MiningStatus> for MiningStatus {
    fn from(s: ehash_iroh::MiningStatus) -> Self {
        Self {
            is_mining: s.is_mining,
            hashrate: s.hashrate_hps,
            shares_submitted: s.shares_submitted,
            shares_accepted: s.shares_accepted,
            uptime_secs: s.uptime_secs,
            upstream: s.upstream,
            mode: match s.mode {
                ehash_iroh::MiningMode::Pool => "pool".to_string(),
                ehash_iroh::MiningMode::Solo => "solo".to_string(),
            },
            active_channels: s.active_channels,
        }
    }
}

impl From<ehash_iroh::TokenBalance> for TokenBalance {
    fn from(b: ehash_iroh::TokenBalance) -> Self {
        let tranches: Vec<TrancheBalance> =
            b.tranches.into_iter().map(TrancheBalance::from).collect();
        Self {
            total_ehash: b.total_ehash,
            units: Self::group_units(&tranches),
            tranches,
            estimated_sats: b.estimated_sats,
        }
    }
}

impl From<ehash_iroh::TrancheBalance> for TrancheBalance {
    fn from(t: ehash_iroh::TrancheBalance) -> Self {
        Self {
            tranche_index: t.tranche_index as u32,
            unit: t.unit,
            keyset_id: t.keyset_id,
            ehash: t.ehash,
            keyset_state: KeysetStateInfo::from(t.keyset_state),
            estimated_sats: t.estimated_sats,
        }
    }
}

impl From<ehash_iroh::KeysetState> for KeysetStateInfo {
    fn from(s: ehash_iroh::KeysetState) -> Self {
        match s {
            ehash_iroh::KeysetState::Active => Self::Active,
            ehash_iroh::KeysetState::Calculating { started_at_height } => {
                Self::Calculating { started_at_height }
            }
            ehash_iroh::KeysetState::Melting { ehash_to_sat_ratio, expires_at_height } => {
                Self::Melting { ehash_to_sat_ratio, expires_at_height }
            }
            ehash_iroh::KeysetState::Expired => Self::Expired,
        }
    }
}

impl From<ehash_iroh::PairAck> for PairAck {
    fn from(a: ehash_iroh::PairAck) -> Self {
        Self {
            daemon_name: a.daemon_name,
            // The iroh PairAck has a ServiceHealth status; we construct a default MiningStatus
            // since the full mining status requires a separate call.
            status: MiningStatus {
                is_mining: a.status.healthy,
                hashrate: 0.0,
                shares_submitted: 0,
                shares_accepted: 0,
                uptime_secs: a.status.uptime_secs,
                upstream: None,
                mode: "pool".to_string(),
                active_channels: 0,
            },
        }
    }
}

impl From<ehash_iroh::MeltResult> for MeltResult {
    fn from(r: ehash_iroh::MeltResult) -> Self {
        Self {
            sat_amount: r.sat_amount,
            payment_preimage: r.payment_preimage,
        }
    }
}

// --- Mint response types for mobile API ---

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct MeltQuoteResponse {
    pub quote_id: String,
    pub amount: u64,
    pub fee_reserve: u64,
    pub expiry: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct MeltPreviewResponse {
    pub sat_amount: u64,
    pub fee_sats: u64,
}

/// Keyset state detail with ID and string-encoded state.
/// (Note: distinct from the `KeysetStateInfo` enum which represents state variants.)
#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct KeysetDetail {
    pub keyset_id: String,
    pub state: String,
    pub active_since: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct ServiceHealth {
    pub service: String,
    pub healthy: bool,
    pub uptime_secs: u64,
    pub version: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tranche(unit: &str, ehash: u64, state: KeysetStateInfo, sats: u64) -> TrancheBalance {
        TrancheBalance {
            tranche_index: crate::units::tranche_index_of(unit).unwrap_or(0) as u32,
            unit: unit.to_string(),
            keyset_id: String::new(),
            ehash,
            keyset_state: state,
            estimated_sats: sats,
        }
    }

    #[test]
    fn units_sum_keysets_of_the_same_unit() {
        let melting = || KeysetStateInfo::Melting {
            ehash_to_sat_ratio: 0.5,
            expires_at_height: 10,
        };
        let units = TokenBalance::group_units(&[
            tranche("ehash", 7, melting(), 3),
            tranche("ehash-t1", 10, KeysetStateInfo::Active, 0),
            tranche("ehash-t0", 4, melting(), 2),
            tranche("ehash-t0", 6, KeysetStateInfo::Active, 0),
        ]);
        let names: Vec<&str> = units.iter().map(|u| u.unit.as_str()).collect();
        assert_eq!(names, ["ehash-t0", "ehash-t1", "ehash"]);
        assert_eq!(
            units[0],
            UnitBalance {
                unit: "ehash-t0".into(),
                tranche_index: Some(0),
                ehash: 10,
                estimated_sats: 2,
                melting_keysets: 1,
            }
        );
        assert_eq!(units[2].tranche_index, None);
    }

    #[test]
    fn iroh_balance_converts_with_units() {
        let b: ehash_iroh::TokenBalance = serde_json::from_value(serde_json::json!({
            "total_ehash": 5,
            "estimated_sats": 0,
            "tranches": [{
                "tranche_index": 3,
                "unit": "ehash-t3",
                "ehash": 5,
                "keyset_id": "00aa",
                "keyset_state": "Active",
                "estimated_sats": 0
            }]
        }))
        .unwrap();
        let b = TokenBalance::from(b);
        assert_eq!(b.tranches[0].unit, "ehash-t3");
        assert_eq!(b.tranches[0].keyset_id, "00aa");
        assert_eq!(b.units.len(), 1);
        assert_eq!(b.units[0].tranche_index, Some(3));
    }
}
