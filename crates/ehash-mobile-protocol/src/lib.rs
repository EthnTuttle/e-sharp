//! Shared protocol types for ehash mobile <-> daemon communication.
//!
//! This crate defines the message types and service contract that both
//! the mobile core (client) and the daemon (server) use. It contains
//! no transport logic -- just the data shapes.

use serde::{Deserialize, Serialize};

/// Request envelope sent from phone to daemon.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "method", content = "params")]
pub enum Request {
    Pair(PairRequest),
    GetMiningStatus,
    GetTokens,
    GetKeysetStates,
    Melt(MeltRequest),
    StreamLogs { filter: Option<String> },
}

/// Response envelope sent from daemon to phone.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum Response {
    PairAck(PairAck),
    MiningStatus(MiningStatus),
    TokenBalance(TokenBalance),
    KeysetStates(Vec<KeysetStateInfo>),
    MeltResult(MeltResult),
    Error { code: u32, message: String },
}

/// Server-initiated push events (daemon -> phone).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", content = "data")]
pub enum PushEvent {
    NewTokens {
        ehash_amount: u64,
        tranche_index: usize,
        /// Currency unit of the tokens (`ehash-t{i}`); empty from older daemons.
        #[serde(default)]
        unit: String,
    },
    KeysetStateChanged { keyset_id: String, new_state: KeysetStateInfo },
    MeltComplete { sat_amount: u64, payment_hash: String },
    LogLine { service: String, level: String, message: String },
    Disconnecting { reason: String },
}

// --- Message types ---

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
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiningStatus {
    pub is_mining: bool,
    pub hashrate: f64,
    pub shares_submitted: u64,
    pub uptime_secs: u64,
    pub upstream: Option<String>,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenBalance {
    pub total_ehash: u64,
    pub tranches: Vec<TrancheBalance>,
    pub estimated_sats: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrancheBalance {
    pub tranche_index: usize,
    /// Cashu currency unit of the keyset (`ehash-t{i}`, or legacy `ehash`).
    /// Empty from older daemons.
    #[serde(default)]
    pub unit: String,
    pub ehash: u64,
    pub keyset_state: KeysetStateInfo,
    pub estimated_sats: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum KeysetStateInfo {
    Active,
    Calculating { started_at_height: u64 },
    Melting { ehash_to_sat_ratio: f64, expires_at_height: u64 },
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeltRequest {
    pub ehash_amount: u64,
    pub keyset_id: Option<String>,
    pub bolt11: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeltResult {
    pub sat_amount: u64,
    pub payment_preimage: Option<String>,
}

/// QR connect payload components.
pub const QR_SCHEME: &str = "ehash";
pub const QR_HOST: &str = "connect";
pub const PAIR_TOKEN_BYTES: usize = 32;
pub const PAIR_TOKEN_EXPIRY_SECS: u64 = 600; // 10 minutes

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_request_serialization_roundtrip() {
        let req = Request::Pair(PairRequest {
            pair_token: "ab".repeat(32),
            phone_node_id: "node123".to_string(),
            hpub: "hpub1test".to_string(),
        });
        let json = serde_json::to_string(&req).unwrap();
        let parsed: Request = serde_json::from_str(&json).unwrap();
        match parsed {
            Request::Pair(p) => assert_eq!(p.hpub, "hpub1test"),
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn test_response_error_variant() {
        let resp = Response::Error { code: 429, message: "rate limited".to_string() };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("429"));
    }

    #[test]
    fn test_push_event_serialization() {
        let event = PushEvent::NewTokens {
            ehash_amount: 1000,
            tranche_index: 0,
            unit: "ehash-t0".to_string(),
        };
        let json = serde_json::to_string(&event).unwrap();
        let parsed: PushEvent = serde_json::from_str(&json).unwrap();
        match parsed {
            PushEvent::NewTokens { ehash_amount, unit, .. } => {
                assert_eq!(ehash_amount, 1000);
                assert_eq!(unit, "ehash-t0");
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn test_unit_defaults_for_older_peers() {
        let event: PushEvent = serde_json::from_str(
            r#"{"event":"NewTokens","data":{"ehash_amount":5,"tranche_index":2}}"#,
        )
        .unwrap();
        assert!(matches!(event, PushEvent::NewTokens { unit, .. } if unit.is_empty()));

        let t: TrancheBalance = serde_json::from_str(
            r#"{"tranche_index":1,"ehash":3,"keyset_state":"Active","estimated_sats":0}"#,
        )
        .unwrap();
        assert!(t.unit.is_empty());
    }
}
