//! Shared types for Boltz swap operations.

use serde::{Deserialize, Serialize};

/// Which chain to claim/refund funds on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ClaimChain {
    Bitcoin,
    Liquid,
}

impl ClaimChain {
    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "bitcoin" | "btc" => Self::Bitcoin,
            _ => Self::Liquid,
        }
    }
}

/// Status of a Boltz swap in our local database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwapStatus {
    Created,
    InvoicePaid,
    Funded,
    Claimed,
    Refunded,
    Expired,
    Failed,
}

impl SwapStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::InvoicePaid => "invoice_paid",
            Self::Funded => "funded",
            Self::Claimed => "claimed",
            Self::Refunded => "refunded",
            Self::Expired => "expired",
            Self::Failed => "failed",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "created" => Self::Created,
            "invoice_paid" => Self::InvoicePaid,
            "funded" => Self::Funded,
            "claimed" => Self::Claimed,
            "refunded" => Self::Refunded,
            "expired" => Self::Expired,
            _ => Self::Failed,
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Claimed | Self::Refunded | Self::Expired | Self::Failed)
    }
}

/// Type discriminant for swaps stored in the DB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SwapType {
    Reverse,
    Submarine,
}

impl SwapType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Reverse => "reverse",
            Self::Submarine => "submarine",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "reverse" => Self::Reverse,
            _ => Self::Submarine,
        }
    }
}

/// A swap record as returned by the HTTP API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwapRecord {
    pub id: String,
    pub swap_type: SwapType,
    pub status: SwapStatus,
    pub amount_sats: u64,
    pub invoice: Option<String>,
    pub lockup_address: Option<String>,
    pub claim_txid: Option<String>,
    pub timeout_block_height: Option<u32>,
    pub created_at: String,
}

/// Info response for the /v1/boltz/info endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoltzInfoResponse {
    pub enabled: bool,
    pub network: String,
    pub claim_chain: String,
    pub limits: Option<BoltzLimits>,
}

/// Limits from Boltz pair info.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoltzLimits {
    pub minimal: u64,
    pub maximal: u64,
}
