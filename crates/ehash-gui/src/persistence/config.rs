use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::types::{Network, ServiceId};
use crate::ui::connection_profile::ConnectionProfile;
use crate::wallet::tranche::TrancheConfig;

/// Slot profile determines the default service set and UI layout.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotProfile {
    /// Full stack operator: runs all services locally.
    #[default]
    Operator,
    /// Remote miner: connects to a remote node via Iroh tunnel.
    Miner,
    /// Custom service selection.
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuiConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub slots: Vec<SlotDefinition>,
    #[serde(default)]
    pub preferences: Preferences,
    #[serde(default)]
    pub connection_profiles: Vec<ConnectionProfile>,
}

impl Default for GuiConfig {
    fn default() -> Self {
        Self {
            version: 1,
            slots: vec![SlotDefinition::default()],
            preferences: Preferences::default(),
            connection_profiles: Vec::new(),
        }
    }
}

/// Transport mode for a slot — local process or SSH remote.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransportMode {
    #[default]
    Local,
    /// SSH transport, referencing a connection profile by name.
    Ssh { profile_name: String },
}

impl TransportMode {
    pub fn display_name(&self) -> &str {
        match self {
            TransportMode::Local => "Local",
            TransportMode::Ssh { .. } => "SSH Remote",
        }
    }

    pub fn is_ssh(&self) -> bool {
        matches!(self, TransportMode::Ssh { .. })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlotDefinition {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub profile: SlotProfile,
    #[serde(default)]
    pub services: Vec<ServiceId>,
    #[serde(default)]
    pub solo_mode: bool,
    #[serde(default)]
    pub data_dir: Option<PathBuf>,
    #[serde(default)]
    pub transport: TransportMode,
    #[serde(default)]
    pub tranches: Vec<TrancheConfig>,
    #[serde(default)]
    pub network: Network,
    /// External bitcoind RPC URL (required for mainnet, optional for regtest).
    /// When set, the slot does NOT spawn its own bitcoind.
    #[serde(default)]
    pub bitcoind_rpc_url: Option<String>,
    /// Path to .env file containing BITCOIND_RPC_* and other secrets.
    #[serde(default)]
    pub env_file: Option<PathBuf>,
    /// Upstream SV2 pool address (host:port) for JDC to connect to.
    #[serde(default)]
    pub upstream_pool_url: Option<String>,
    /// Upstream pool's Noise authority public key (hex).
    #[serde(default)]
    pub upstream_pool_pubkey: Option<String>,
    /// Mining username (SV1 user field — hpub or pool account name).
    #[serde(default)]
    pub mining_username: Option<String>,
    /// Remote Iroh node ID for the tunnel to connect to (JDC/mint endpoint).
    #[serde(default)]
    pub iroh_remote_node_id: Option<String>,
    /// Iroh connection ticket (contains node_id + relay hints, base32 encoded).
    #[serde(default)]
    pub iroh_connection_ticket: Option<String>,
}

impl Default for SlotDefinition {
    fn default() -> Self {
        Self {
            name: "Default".to_string(),
            profile: SlotProfile::Operator,
            services: ServiceId::ALL.to_vec(),
            solo_mode: false,
            data_dir: None,
            transport: TransportMode::Local,
            tranches: Vec::new(),
            network: Network::default(),
            bitcoind_rpc_url: None,
            env_file: None,
            upstream_pool_url: None,
            upstream_pool_pubkey: None,
            mining_username: None,
            iroh_remote_node_id: None,
            iroh_connection_ticket: None,
        }
    }
}

impl SlotDefinition {
    /// Create a new slot with the Miner profile and its default services.
    pub fn new_miner(name: String) -> Self {
        Self {
            name,
            profile: SlotProfile::Miner,
            services: ServiceId::miner_services(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preferences {
    #[serde(default = "default_log_lines")]
    pub log_lines: usize,
    #[serde(default)]
    pub auto_restart: bool,
    #[serde(default)]
    pub mint_url: Option<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            log_lines: 1000,
            auto_restart: false,
            mint_url: None,
        }
    }
}

fn default_version() -> u32 {
    1
}

fn default_log_lines() -> usize {
    1000
}
