use crate::persistence::config::GuiConfig;
use crate::supervisor::monitor::ProcessStats;
use crate::types::{ServiceId, ServiceState, SlotId};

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
}

#[derive(Debug, Clone, Default)]
pub struct WalletState {
    pub total_balance: u64,
    pub keysets: Vec<KeysetBalance>,
    pub pending_melt: Option<PendingMelt>,
}

#[derive(Debug, Clone)]
pub struct KeysetBalance {
    pub keyset_id: String,
    pub balance: u64,
    pub state: KeysetLifecycle,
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
