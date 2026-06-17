use crate::persistence::config::GuiConfig;
use crate::supervisor::monitor::ProcessStats;
use crate::types::{ServiceId, ServiceState, SlotId};

/// Metrics retrieved from a remote daemon via Iroh RPC.
#[derive(Debug, Clone, Default)]
pub struct RemoteMetrics {
    pub connected: bool,
    pub translator_miners: Option<u32>,
    pub translator_upstream: Option<bool>,
    pub translator_uptime_secs: Option<u64>,
    pub mint_active_keysets: Option<u32>,
    pub mint_shares_minted: Option<u64>,
}

#[derive(Debug, Clone)]
pub enum SlotCommand {
    StartService { slot: SlotId, service: ServiceId },
    StopService { slot: SlotId, service: ServiceId },
    StartAll { slot: SlotId },
    StopAll { slot: SlotId },
    RestartSlot(SlotId),
    RefreshWallet,
    /// GUI is shutting down — save runtime state without killing processes.
    SaveShutdownState,
}

#[derive(Debug, Clone)]
pub enum SlotEvent {
    ServiceStateChanged {
        slot: SlotId,
        service: ServiceId,
        state: ServiceState,
    },
    LogLine {
        slot: SlotId,
        service: ServiceId,
        line: String,
    },
    WalletUpdate(WalletState),
    Error {
        slot: SlotId,
        msg: String,
    },
    /// Resource usage update for a running service.
    ResourceUpdate {
        slot: SlotId,
        service: ServiceId,
        stats: ProcessStats,
    },
    /// Configuration file was reloaded from disk.
    ConfigReloaded(GuiConfig),
    /// Bitcoind sync progress for a slot (IBD gate).
    SyncProgress {
        slot: SlotId,
        progress: f64,
        blocks: u64,
        headers: u64,
        synced: bool,
    },
    /// A wallet-bearing service died and requires operator confirmation before restart.
    RestartRequired {
        slot: SlotId,
        service: ServiceId,
        reason: String,
    },
    /// Result of a Lightning channel management operation (connect, open, close).
    LnOperationResult {
        success: bool,
        message: String,
    },
    /// A new on-chain funding address was received from the LDK node.
    FundingAddress(String),
    /// Remote daemon metrics received via Iroh RPC polling.
    RemoteMetrics {
        slot: SlotId,
        metrics: RemoteMetrics,
    },
}

#[derive(Debug, Clone, Default)]
pub struct WalletState {
    pub total_balance: u64,
    pub keysets: Vec<KeysetBalance>,
    pub pending_melt: Option<PendingMelt>,
    pub tranche_config: Option<TrancheConfig>,
    pub node_info: Option<NodeInfo>,
}

#[derive(Debug, Clone)]
pub struct NodeInfo {
    pub mint_name: String,
    pub mint_version: String,
    pub sv2_port: u16,
    pub http_port: u16,
    pub authority_pubkey: String,
    pub bolt12_offer: Option<String>,
    pub ldk_node_id: Option<String>,
    pub ldk_listen_port: Option<u16>,
    pub ldk_channels: Vec<ChannelInfo>,
    pub ldk_onchain_balance_sats: u64,
    pub ldk_ln_balance_sats: u64,
}

#[derive(Debug, Clone)]
pub struct ChannelInfo {
    pub channel_id: String,
    pub peer_node_id: String,
    pub capacity_sats: u64,
    pub local_balance_sats: u64,
    pub remote_balance_sats: u64,
    pub is_usable: bool,
}

#[derive(Debug, Clone)]
pub struct TrancheConfig {
    pub tranches: Vec<TrancheDisplay>,
    pub melting_expiry_blocks: u64,
}

#[derive(Debug, Clone)]
pub struct TrancheDisplay {
    pub index: usize,
    pub tier_label: String,
    pub difficulty_min: u64,
    pub difficulty_max: u64,
    pub payout_multiplier: f64,
}

#[derive(Debug, Clone)]
pub struct KeysetBalance {
    pub keyset_id: String,
    pub balance: u64,
    pub state: KeysetLifecycle,
    pub tranche_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeysetLifecycle {
    Active,
    Calculating,
    Melting,
    Expired,
}

#[derive(Debug, Clone)]
pub struct PendingMelt {
    pub keyset_id: String,
    pub amount: u64,
    pub invoice: String,
    pub estimated_sats: u64,
}
