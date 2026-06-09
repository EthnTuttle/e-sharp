//! Configuration schema for Iroh connectivity.

use serde::{Deserialize, Serialize};

/// Top-level Iroh configuration for a daemon.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct IrohConfig {
    /// Whether Iroh transport is enabled.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Path to the Ed25519 secret key file.
    pub secret_key_path: Option<String>,
    /// Enable DHT discovery.
    #[serde(default = "default_true")]
    pub discovery_dht: bool,
    /// Enable local (mDNS) discovery.
    #[serde(default = "default_true")]
    pub discovery_local: bool,
    /// Optional relay URL override.
    pub relay_url: Option<String>,
}

impl Default for IrohConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            secret_key_path: None,
            discovery_dht: true,
            discovery_local: true,
            relay_url: None,
        }
    }
}

/// Admission configuration section.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct IrohAdmissionConfig {
    /// Admission mode.
    #[serde(default)]
    pub mode: AdmissionModeConfig,
    /// Statically-configured allowed node IDs.
    #[serde(default)]
    pub allowed_node_ids: Vec<String>,
}

impl Default for IrohAdmissionConfig {
    fn default() -> Self {
        Self {
            mode: AdmissionModeConfig::PairThenAllowlist,
            allowed_node_ids: Vec::new(),
        }
    }
}

/// Admission mode for deserialization from config files.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AdmissionModeConfig {
    Open,
    Allowlist,
    #[default]
    PairThenAllowlist,
}

fn default_true() -> bool {
    true
}
