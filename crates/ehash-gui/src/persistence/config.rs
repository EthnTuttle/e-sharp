use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::types::ServiceId;

/// Per-service configuration: unit name override and connection details.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceConfig {
    /// Systemd unit name (e.g. "bitcoind.service"). If None, uses ServiceId::default_unit_name().
    #[serde(default)]
    pub unit_name: Option<String>,
    /// Whether this service is enabled (shown in UI and managed).
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            unit_name: None,
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    /// Per-service overrides. Missing entries use defaults.
    #[serde(default)]
    pub services: HashMap<ServiceId, ServiceConfig>,
    /// Path to .env file with BITCOIND_RPC_* credentials for sync gate / mint.
    #[serde(default)]
    pub env_file: Option<PathBuf>,
    /// Mint HTTP URL for wallet operations.
    #[serde(default)]
    pub mint_url: Option<String>,
    /// SSH destination for remote services (e.g. "radio@192.168.1.105").
    /// When set, services listed in `remote_services` are managed via SSH
    /// instead of local systemctl.
    #[serde(default)]
    pub remote_host: Option<String>,
    /// Unit names that should be managed on the remote host via SSH.
    /// Example: ["ehash-mint.service", "ehash-jdc.service"]
    #[serde(default)]
    pub remote_services: Vec<String>,
    #[serde(default)]
    pub preferences: Preferences,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: 1,
            services: HashMap::new(),
            env_file: None,
            mint_url: None,
            remote_host: None,
            remote_services: Vec::new(),
            preferences: Preferences::default(),
        }
    }
}

impl AppConfig {
    /// Get the effective unit name for a service.
    pub fn unit_name(&self, service: ServiceId) -> String {
        self.services
            .get(&service)
            .and_then(|s| s.unit_name.clone())
            .unwrap_or_else(|| service.default_unit_name().to_string())
    }

    /// Check if a service is enabled.
    pub fn is_enabled(&self, service: ServiceId) -> bool {
        self.services
            .get(&service)
            .map(|s| s.enabled)
            .unwrap_or(true)
    }

    /// Check if a service should be managed on a remote host via SSH.
    /// Returns true when `remote_host` is set and the service's unit name
    /// appears in `remote_services`.
    pub fn is_remote(&self, service: ServiceId) -> bool {
        if self.remote_host.is_none() {
            return false;
        }
        let unit = self.unit_name(service);
        self.remote_services.iter().any(|s| s == &unit)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preferences {
    #[serde(default = "default_log_lines")]
    pub log_lines: usize,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { log_lines: 1000 }
    }
}

fn default_version() -> u32 {
    1
}

fn default_log_lines() -> usize {
    1000
}
