use serde::{Deserialize, Serialize};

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
    NewTokens { ehash_amount: u64, tranche_index: usize },
    KeysetStateChanged { keyset_id: String, new_state: KeysetStateInfo },
    MeltComplete { sat_amount: u64, payment_hash: String },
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
