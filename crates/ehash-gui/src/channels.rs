use std::path::PathBuf;

use crate::persistence::config::AppConfig;
use crate::supervisor::discovery::BinaryInfo;
use crate::supervisor::monitor::ProcessStats;
use crate::supervisor::rpc_check::BitcoindStatus;
use crate::supervisor::systemd::UnitFileState;
use crate::types::{ServiceId, ServiceState};
use crate::ui::setup_wizard::Role;

/// Full operator configuration collected by the wizard.
#[derive(Debug, Clone)]
pub struct OperatorMintConfig {
    pub mint_binary: PathBuf,
    pub bitcoind_rpc_url: String,
    pub cookie_path: Option<PathBuf>,
    // SV2
    pub sv2_listen_host: String,
    pub sv2_listen_port: u16,
    pub sv2_authority_secret_key: String,
    pub sv2_authority_public_key: String,
    pub sv2_max_connections: u32,
    // Mint HTTP
    pub mint_listen_host: String,
    pub mint_listen_port: u16,
    pub mint_name: String,
    pub mint_description: String,
    pub mint_base_reward: u64,
    pub mint_block_bonus_multiplier: u64,
    // Database
    pub db_path: String,
}

#[derive(Debug, Clone)]
pub enum Command {
    StartService(ServiceId),
    StopService(ServiceId),
    StartAll,
    StopAll,
    RestartService(ServiceId),
    SaveShutdownState,

    // Wizard commands
    RunSetupDetection,
    DiscoverBinaries { names: Vec<String> },
    DetectCookiePath,
    TestBitcoindRpc { url: String, cookie_path: Option<PathBuf> },
    TestIrohConnection { node_id: String, relay_url: String },
    WriteUnitsAndLaunch {
        role: Role,
        operator_config: Option<OperatorMintConfig>,
        // Miner fields
        translator_binary: PathBuf,
        tunnel_binary: Option<PathBuf>,
        remote_node_id: String,
    },
}

#[derive(Debug, Clone)]
pub enum Event {
    ServiceStateChanged { service: ServiceId, state: ServiceState },
    LogLine { service: ServiceId, line: String },
    WalletUpdate(WalletState),
    Error { msg: String },
    ResourceUpdate { service: ServiceId, stats: ProcessStats },
    ConfigReloaded(AppConfig),
    SetupDetection {
        mint_unit: UnitFileState,
        translator_unit: UnitFileState,
        mint_active: bool,
        translator_active: bool,
    },

    // Wizard events
    SetupNeeded(bool),
    BinaryDiscovered { name: String, info: Option<BinaryInfo> },
    CookiePathDetected(Option<PathBuf>),
    BitcoindRpcResult(Result<BitcoindStatus, String>),
    IrohConnectionResult(Result<(), String>),
    UnitWriteResult(Result<(), String>),
    ServiceLaunchProgress { service: String, success: bool },
    SetupComplete,
}

#[derive(Debug, Clone)]
pub enum LdkActionResult {
    Success(String),
    Error(String),
}

#[derive(Debug, Clone, Default)]
pub struct WalletState {
    pub total_balance: u64,
    pub keysets: Vec<KeysetBalance>,
    pub pending_melt: Option<PendingMelt>,
    pub tranche_config: Option<TrancheConfig>,
    pub node_info: Option<NodeInfo>,
    pub ldk_action_result: Option<LdkActionResult>,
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
    pub user_channel_id: String,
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
}
