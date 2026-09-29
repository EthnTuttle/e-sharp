use std::path::PathBuf;

use crate::persistence::config::AppConfig;
use crate::supervisor::discovery::BinaryInfo;
use crate::supervisor::metrics_poller::StructuredMetricsMap;
use crate::supervisor::monitor::ProcessStats;
use crate::supervisor::rpc_check::BitcoindStatus;
use crate::supervisor::systemd::UnitFileState;
use crate::types::{ServiceId, ServiceState};
use crate::ui::setup_wizard::Role;

/// JDC operating mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JdcMode {
    FullTemplate,
    CoinbaseOnly,
    SoloMining,
    PoolMining,
}

impl JdcMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            JdcMode::FullTemplate => "FULLTEMPLATE",
            JdcMode::CoinbaseOnly => "COINBASEONLY",
            JdcMode::SoloMining => "SOLOMINING",
            JdcMode::PoolMining => "POOLMINING",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            JdcMode::FullTemplate => "Full template mining (declare custom block templates)",
            JdcMode::CoinbaseOnly => "Coinbase-only (pool provides templates, you set coinbase)",
            JdcMode::SoloMining => "Solo mining (no pool, submit blocks directly)",
            JdcMode::PoolMining => "Pool mining (pool provides everything)",
        }
    }
}

/// Bitcoin Core IPC major version a new JDC config uses. Bitcoin Core 31
/// no longer serves the version 30 mining interface.
pub const DEFAULT_BITCOIN_CORE_IPC_VERSION: u8 = 31;

/// Template provider type for JDC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JdcTpType {
    Sv2Tp { address: String },
    /// `version` is the Bitcoin Core IPC major version (30 or 31) and must
    /// match the node.
    BitcoinCoreIpc { version: u8, network: String, data_dir: String },
}

/// Result of checking whether a bitcoin node systemd service supports IPC.
#[derive(Debug, Clone)]
pub enum BitcoinIpcDiagnosis {
    /// IPC socket already exists and is connectable.
    SocketReady,
    /// Service found but uses `bitcoind` — `bitcoin-node` is available at this path.
    NeedsSwitch {
        service_path: PathBuf,
        bitcoin_node_bin: PathBuf,
    },
    /// No bitcoin service found at all.
    NoServiceFound,
    /// Service found but binary is not from an IPC-capable build.
    NotIpcCapable { service_path: PathBuf },
}

/// A single upstream pool/JDS entry for JDC.
#[derive(Debug, Clone)]
pub struct JdcUpstream {
    pub authority_pubkey: String,
    pub pool_address: String,
    pub pool_port: u16,
    pub jds_address: String,
    pub jds_port: u16,
    pub user_identity: String,
}

/// Translator upstream connection type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranslatorUpstream {
    /// Connect to a local JDC instance.
    LocalJdc { port: u16, authority_pubkey: String },
    /// Connect via iroh tunnel to a remote pool.
    RemoteTunnel {
        tunnel_port: u16,
        authority_pubkey: String,
    },
}

/// Full translator configuration collected by the wizard.
#[derive(Debug, Clone)]
pub struct MinerTranslatorConfig {
    pub translator_binary: PathBuf,
    pub upstream: TranslatorUpstream,
    pub user_identity: String,
    pub downstream_port: u16,
}

/// Full JDC configuration collected by the wizard.
#[derive(Debug, Clone)]
pub struct JdcConfig {
    pub jdc_binary: PathBuf,
    pub listening_address: String,
    pub authority_public_key: String,
    pub authority_secret_key: String,
    pub mode: JdcMode,
    pub tp_type: JdcTpType,
    pub mint_address: String,
    pub mint_port: u16,
    pub mint_authority_pubkey: String,
    pub upstreams: Vec<JdcUpstream>,
}

/// Preset tranche configurations for the mint wizard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranchePreset {
    /// 5-tier mainnet config covering ratio 0 to 50+.
    /// Balanced curve — moderate supply compression, moderate weight spread.
    Mainnet5Tier,
    /// 5-tier aggressive luck reward — steep weight curve (1/4/16/64/256).
    /// Lucky shares are worth dramatically more. High-variance, high-reward.
    AggressiveLuck,
    /// 5-tier flat issuance — equal base_reward, weights differentiate only.
    /// Every share earns proportionally; weights give mild preference to luck.
    FlatIssuance,
    /// 3-tier simple config — low/mid/high luck bands. Easy to reason about.
    Simple3Tier,
    /// Single catch-all tranche (testnet/dev)
    SingleCatchAll,
    /// User-defined custom tranches
    Custom,
}

/// A single tranche entry for the wizard config.
#[derive(Debug, Clone)]
pub struct TrancheEntry {
    pub floor: f64,
    pub ceiling: f64,
    pub base_reward: u64,
    pub weight: u64,
}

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
    // Tranches
    pub tranche_preset: TranchePreset,
    pub tranches: Vec<TrancheEntry>,
}

#[derive(Debug, Clone)]
pub enum Command {
    StartService(ServiceId),
    StopService(ServiceId),
    StartAll,
    StopAll,
    RestartService(ServiceId),
    SaveShutdownState,
    /// Config was reloaded from disk; supervisor re-derives topology (remote_host,
    /// remote_services) and re-runs detection under the new placement.
    ConfigChanged(AppConfig),

    // Wizard commands
    RunSetupDetection,
    DiscoverBinaries {
        names: Vec<String>,
    },
    DetectCookiePath,
    TestBitcoindRpc {
        url: String,
        cookie_path: Option<PathBuf>,
    },
    TestIrohConnection {
        node_id: String,
        relay_url: String,
    },
    TestTpConnection {
        address: String,
    },
    TestTpIpc {
        network: String,
        data_dir: String,
    },
    CheckBitcoinIpc {
        network: String,
        data_dir: String,
    },
    EnableBitcoinIpc {
        service_path: PathBuf,
        bitcoin_node_bin: PathBuf,
    },
    RestartBitcoinNode,
    WriteUnitsAndLaunch {
        role: Role,
        operator_config: Option<OperatorMintConfig>,
        jdc_config: Option<JdcConfig>,
        translator_config: Option<MinerTranslatorConfig>,
        // Miner fields
        translator_binary: PathBuf,
        tunnel_binary: Option<PathBuf>,
        remote_node_id: String,
    },

    // Database reset commands
    ResetWalletDb,
    ResetMintDb,
    ResetAllDbs,
}

#[derive(Debug, Clone)]
pub enum Event {
    ServiceStateChanged {
        service: ServiceId,
        state: ServiceState,
    },
    LogLine {
        service: ServiceId,
        line: String,
    },
    WalletUpdate(WalletState),
    Error {
        msg: String,
    },
    ResourceUpdate {
        service: ServiceId,
        stats: ProcessStats,
    },
    ConfigReloaded(AppConfig),
    /// Reachability of the remote SSH host changed (edge-debounced by the supervisor).
    RemoteHostHealth {
        host: String,
        reachable: bool,
    },
    SetupDetection {
        mint_unit: UnitFileState,
        translator_unit: UnitFileState,
        mint_active: bool,
        translator_active: bool,
    },

    // Structured metrics from API polling
    StructuredMetrics(StructuredMetricsMap),

    // Lightning view events
    PaymentsUpdate(PaymentsState),
    PaymentsSummaryUpdate(Option<PaymentsSummary>),
    LnurlUpdate(LnurlViewState),
    LnurlInvoicesUpdate(Vec<LnurlInvoiceEntry>),
    PeersUpdate(Vec<PeerInfo>),

    // Boltz swap events
    BoltzInfoUpdate(BoltzInfo),
    BoltzSwapsUpdate {
        active: Vec<BoltzSwapEntry>,
        history: Vec<BoltzSwapEntry>,
    },
    BoltzSwapCreated(String),
    BoltzError(String),

    // Wizard events
    SetupNeeded(bool),
    BinaryDiscovered {
        name: String,
        info: Option<BinaryInfo>,
    },
    CookiePathDetected(Option<PathBuf>),
    BitcoindRpcResult(Result<BitcoindStatus, String>),
    IrohConnectionResult(Result<(), String>),
    TpConnectionResult(Result<(), String>),
    BitcoinIpcCheckResult(BitcoinIpcDiagnosis),
    BitcoinIpcEnableResult(Result<(), String>),
    UnitWriteResult(Result<(), String>),
    ServiceLaunchProgress {
        service: String,
        success: bool,
    },
    SetupComplete,

    // Database reset results
    DbResetResult {
        success: bool,
        message: String,
    },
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
    /// `keysets` summed per currency unit (one per tranche, plus legacy).
    pub tranches: Vec<crate::wallet::tranche::TrancheBalance>,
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
    /// Whether the LDK admin endpoint was actually reachable this refresh. When
    /// false the balances/channels above are UNKNOWN (tunnel down / endpoint
    /// error), not genuinely zero — the UI must show "unavailable", not "0 sats".
    pub ldk_reachable: bool,
}

#[derive(Debug, Clone)]
pub struct ChannelInfo {
    pub user_channel_id: String,
    pub channel_id: String,
    pub peer_node_id: String,
    pub capacity_sats: u64,
    pub local_balance_sats: u64,
    pub remote_balance_sats: u64,
    pub inbound_capacity_msat: u64,
    pub is_usable: bool,
    pub is_ready: bool,
}

#[derive(Debug, Clone)]
pub struct PeerInfo {
    pub node_id: String,
    pub address: String,
    pub is_connected: bool,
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
    /// Currency unit (`ehash-t{i}`, legacy `ehash`, or `unknown` when the
    /// mint could not be asked).
    pub unit: String,
    pub balance: u64,
    pub state: KeysetLifecycle,
    pub tranche_index: usize,
    /// Sats per ehash, for Melting keysets.
    pub ehash_to_sat_ratio: Option<f64>,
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

// ─── Lightning View State ───────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LnTab {
    Overview,
    Channels,
    Payments,
    Liquidity,
    Lnurl,
}

impl Default for LnTab {
    fn default() -> Self {
        Self::Overview
    }
}

#[derive(Debug, Clone, Default)]
pub struct LightningViewState {
    pub active_tab: LnTab,
    pub payments_state: PaymentsState,
    pub lnurl_state: LnurlViewState,
    pub peers: Vec<PeerInfo>,
    /// True once peers have been fetched at least once, so the Channels tab
    /// auto-fetches exactly once on first open instead of showing a misleading
    /// "No peers connected" until the operator clicks Refresh.
    pub peers_loaded: bool,
    pub selected_channel_id: Option<String>,
    pub confirm_force_close: Option<String>,
}

// ─── Payments ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentFilter {
    All,
    Inbound,
    Outbound,
    Failed,
}

impl Default for PaymentFilter {
    fn default() -> Self {
        Self::All
    }
}

#[derive(Debug, Clone, Default)]
pub struct PaymentsState {
    pub entries: Vec<PaymentEntry>,
    pub summary: Option<PaymentsSummary>,
    pub filter: PaymentFilter,
    pub page: u32,
    pub total_count: usize,
    pub loading: bool,
    /// True once a fetch has *completed* (even with zero results). Distinguishes
    /// "never fetched" from "fetched, empty" so the view auto-fetches exactly
    /// once instead of busy-looping every frame while the list is empty.
    pub loaded: bool,
    /// Set when the last fetch failed (endpoint unreachable / error). Lets the
    /// view show "unavailable" instead of a misleading "No payments found."
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PaymentEntry {
    pub payment_id: String,
    pub direction: String,
    pub amount_msat: Option<u64>,
    pub status: String,
    pub kind: String,
    pub timestamp: Option<u64>,
    pub payment_hash: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PaymentsSummary {
    pub inbound_24h_msat: u64,
    pub outbound_24h_msat: u64,
    pub total_inbound_msat: u64,
    pub total_outbound_msat: u64,
    pub total_count: usize,
}

// ─── LNURL ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct LnurlViewState {
    pub status: Option<LnurlStatus>,
    pub invoices: Vec<LnurlInvoiceEntry>,
    pub loading: bool,
    /// True once a status fetch has completed (even on error), so the tab
    /// auto-fetches exactly once on first open rather than sitting on the
    /// "not configured or loading" placeholder until a manual Refresh.
    pub loaded: bool,
    /// Set when the last status fetch failed, to distinguish "unavailable"
    /// from "not configured".
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LnurlStatus {
    pub enabled: bool,
    pub lightning_address: String,
    pub domain: String,
    pub min_sendable_msat: u64,
    pub max_sendable_msat: u64,
    pub invoices_issued: u32,
    pub invoices_paid: u32,
}

#[derive(Debug, Clone)]
pub struct LnurlInvoiceEntry {
    pub payment_hash: String,
    pub amount_msat: u64,
    pub created_at: u64,
    pub comment: Option<String>,
    pub settled: bool,
}

// ─── Boltz Swaps ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct BoltzViewState {
    pub info: Option<BoltzInfo>,
    pub active_swaps: Vec<BoltzSwapEntry>,
    pub history: Vec<BoltzSwapEntry>,
    pub show_reverse_form: bool,
    pub show_submarine_form: bool,
    pub reverse_amount: String,
    pub submarine_invoice: String,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BoltzInfo {
    pub enabled: bool,
    pub network: String,
    pub claim_chain: String,
    pub min_sats: u64,
    pub max_sats: u64,
}

#[derive(Debug, Clone)]
pub struct BoltzSwapEntry {
    pub id: String,
    pub swap_type: String,
    pub status: String,
    pub amount_sats: u64,
    pub created_at: String,
}
