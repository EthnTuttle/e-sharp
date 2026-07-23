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
    /// bitcoind cookie path ON THE REMOTE HOST. Tunneled RPC authenticates with
    /// the remote cookie, not the local one. `None` ⇒ "~/.bitcoin/.cookie" on
    /// the remote host.
    #[serde(default)]
    pub remote_bitcoind_cookie_path: Option<String>,
    /// Real listen ports of the remote daemons (the connect side of each SSH
    /// `-L` forward). All standard by default, so the common case needs no config.
    #[serde(default)]
    pub remote_ports: RemotePorts,
    #[serde(default)]
    pub preferences: Preferences,
}

/// Real listen ports of the remote daemons' data-plane endpoints, used as the
/// destination of each local SSH port-forward.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemotePorts {
    #[serde(default = "default_bitcoind_rpc_port")]
    pub bitcoind_rpc: u16,
    #[serde(default = "default_mint_http_port")]
    pub mint_http: u16,
    /// The cdk-ldk-node admin web server port (mint's ldk web_port) that serves
    /// the Lightning /api/* management endpoints.
    #[serde(default = "default_mint_ldk_web_port")]
    pub mint_ldk_web: u16,
    #[serde(default = "default_jdc_monitoring_port")]
    pub jdc_monitoring: u16,
    #[serde(default = "default_translator_monitoring_port")]
    pub translator_monitoring: u16,
}

fn default_bitcoind_rpc_port() -> u16 {
    8332
}
fn default_mint_http_port() -> u16 {
    8092
}
fn default_mint_ldk_web_port() -> u16 {
    8094
}
fn default_jdc_monitoring_port() -> u16 {
    8081
}
fn default_translator_monitoring_port() -> u16 {
    8080
}

impl Default for RemotePorts {
    fn default() -> Self {
        Self {
            bitcoind_rpc: default_bitcoind_rpc_port(),
            mint_http: default_mint_http_port(),
            mint_ldk_web: default_mint_ldk_web_port(),
            jdc_monitoring: default_jdc_monitoring_port(),
            translator_monitoring: default_translator_monitoring_port(),
        }
    }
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
            remote_bitcoind_cookie_path: None,
            remote_ports: RemotePorts::default(),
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

    /// Where a service runs: `None` = local, `Some(host)` = remote host label.
    /// Drives the per-service location badge and the HUD header suffix.
    pub fn service_location(&self, service: ServiceId) -> Option<&str> {
        if self.is_remote(service) {
            self.remote_host.as_deref()
        } else {
            None
        }
    }

    /// True if any enabled service is managed on the remote host. Drives the
    /// host-health line in the left panel.
    pub fn has_remote_services(&self) -> bool {
        self.remote_host.is_some()
            && ServiceId::ALL
                .iter()
                .any(|&s| self.is_enabled(s) && self.is_remote(s))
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
