//! Shared RPC types for the ehash Iroh connectivity layer.

use serde::{Deserialize, Serialize};

/// Current mining status reported by the JDC daemon.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MiningStatus {
    pub is_mining: bool,
    pub hashrate_hps: f64,
    pub shares_submitted: u64,
    pub shares_accepted: u64,
    pub uptime_secs: u64,
    pub upstream: Option<String>,
    pub mode: MiningMode,
    pub active_channels: u32,
}

/// Mining mode: pool or solo.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum MiningMode {
    Pool,
    Solo,
}

/// Aggregate token balance across all tranches.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TokenBalance {
    pub total_ehash: u64,
    pub tranches: Vec<TrancheBalance>,
    pub estimated_sats: u64,
}

/// Balance for a single tranche.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TrancheBalance {
    pub tranche_index: usize,
    /// Cashu currency unit of the keyset (`ehash-t{i}`, or legacy `ehash`).
    #[serde(default)]
    pub unit: String,
    pub ehash: u64,
    pub keyset_id: String,
    pub keyset_state: KeysetState,
    pub estimated_sats: u64,
}

/// Lifecycle state of a keyset.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum KeysetState {
    Active,
    Calculating { started_at_height: u64 },
    Melting { ehash_to_sat_ratio: f64, expires_at_height: u64 },
    Expired,
}

/// A token event emitted when new tokens are minted.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TokenEvent {
    pub ehash_amount: u64,
    pub keyset_id: String,
    pub tranche_index: usize,
}

/// Notification when a keyset changes state.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct KeysetStateChange {
    pub keyset_id: String,
    pub old_state: KeysetState,
    pub new_state: KeysetState,
}

/// Health status for any service.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ServiceHealth {
    pub service: String,
    pub healthy: bool,
    pub uptime_secs: u64,
    pub version: String,
}

/// A single log line emitted by a daemon.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LogLine {
    pub timestamp: i64,
    pub level: LogLevel,
    pub message: String,
}

/// Log severity level.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

/// Filter for log streaming requests.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct LogFilter {
    pub level: Option<LogLevel>,
    pub contains: Option<String>,
    pub last_n: Option<usize>,
}

/// Request to pair a new client with a daemon.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PairRequest {
    /// 32-byte hex token, single-use, 10-minute expiry.
    pub pair_token: String,
    /// The connecting client's Iroh NodeId.
    pub client_node_id: String,
    /// Mining identity public key (mobile only).
    pub hpub: Option<String>,
}

/// Acknowledgment after successful pairing.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PairAck {
    pub daemon_name: String,
    pub node_id: String,
    pub version: String,
    pub status: ServiceHealth,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub mint_node_id: Option<String>,
}

/// Request a melt quote for converting ehash tokens to sats.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MeltQuoteRequest {
    pub keyset_id: String,
    pub amount: u64,
    pub bolt11: String,
}

/// Response containing the melt quote details.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MeltQuoteResponse {
    pub quote_id: String,
    pub amount: u64,
    pub fee_reserve: u64,
    pub expiry: i64,
}

/// Request to execute a melt (redeem tokens for sats).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MeltExecuteRequest {
    pub quote_id: String,
    pub proofs: Vec<ProofForMelt>,
}

/// A single proof submitted for melting.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProofForMelt {
    pub keyset_id: String,
    pub amount: u64,
    pub secret: String,
    pub c: String,
}

/// Result of a melt operation.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MeltResult {
    /// "paid", "pending", or "failed"
    pub state: String,
    pub sat_amount: u64,
    pub payment_preimage: Option<String>,
}

/// Request to generate a BOLT11 invoice (used by LNURL-pay proxy flow).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GenerateBolt11Request {
    pub amount_msat: u64,
    pub metadata_hash_hex: String,
    pub expiry_secs: u32,
    pub description: String,
}

/// Response containing a generated BOLT11 invoice.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GenerateBolt11Response {
    pub bolt11: String,
    pub payment_hash: String,
}

/// Request to check settlement status of a Lightning payment.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CheckPaymentRequest {
    pub payment_hash: String,
}

/// Response with payment settlement status.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CheckPaymentResponse {
    pub settled: bool,
    pub preimage: Option<String>,
}
