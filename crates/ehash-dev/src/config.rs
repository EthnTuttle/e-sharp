//! Configuration for the development environment.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Development environment configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevConfig {
    /// Base directory for all data (logs, state, etc.)
    #[serde(default = "default_data_dir")]
    pub data_dir: PathBuf,

    /// Bitcoin Core configuration
    #[serde(default)]
    pub bitcoind: BitcoindConfig,

    /// Pool configuration
    #[serde(default)]
    pub pool: PoolConfig,

    /// JDS configuration
    #[serde(default)]
    pub jds: JdsConfig,

    /// Template Provider configuration
    #[serde(default)]
    pub template_provider: TemplateProviderConfig,

    /// ehash-jdc configuration
    #[serde(default)]
    pub jdc: JdcConfig,

    /// ehash-translator configuration
    #[serde(default)]
    pub translator: TranslatorConfig,
}

impl Default for DevConfig {
    fn default() -> Self {
        Self {
            data_dir: default_data_dir(),
            bitcoind: BitcoindConfig::default(),
            pool: PoolConfig::default(),
            jds: JdsConfig::default(),
            template_provider: TemplateProviderConfig::default(),
            jdc: JdcConfig::default(),
            translator: TranslatorConfig::default(),
        }
    }
}

impl DevConfig {
    /// Loads configuration from a TOML file.
    pub fn from_file(path: impl AsRef<std::path::Path>) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let config: Self = toml::from_str(&content)?;
        Ok(config)
    }

    /// Returns the logs directory.
    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    /// Returns the bitcoind data directory.
    pub fn bitcoind_data_dir(&self) -> PathBuf {
        self.data_dir.join("bitcoind")
    }
}

fn default_data_dir() -> PathBuf {
    std::env::var("EHASH_DEV_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(".ehash-dev"))
}

/// Bitcoin Core configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BitcoindConfig {
    /// Path to bitcoind binary
    #[serde(default = "default_bitcoind_bin")]
    pub bin: String,

    /// RPC port
    #[serde(default = "default_bitcoind_rpc_port")]
    pub rpc_port: u16,

    /// P2P port
    #[serde(default = "default_bitcoind_p2p_port")]
    pub p2p_port: u16,

    /// RPC user
    #[serde(default = "default_rpc_user")]
    pub rpc_user: String,

    /// RPC password
    #[serde(default = "default_rpc_password")]
    pub rpc_password: String,
}

impl Default for BitcoindConfig {
    fn default() -> Self {
        Self {
            bin: default_bitcoind_bin(),
            rpc_port: default_bitcoind_rpc_port(),
            p2p_port: default_bitcoind_p2p_port(),
            rpc_user: default_rpc_user(),
            rpc_password: default_rpc_password(),
        }
    }
}

fn default_bitcoind_bin() -> String {
    "bitcoind".to_string()
}

fn default_bitcoind_rpc_port() -> u16 {
    18443
}

fn default_bitcoind_p2p_port() -> u16 {
    18444
}

fn default_rpc_user() -> String {
    "ehashdev".to_string()
}

fn default_rpc_password() -> String {
    "ehashdev".to_string()
}

/// Pool configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolConfig {
    /// Path to pool binary
    #[serde(default = "default_pool_bin")]
    pub bin: String,

    /// Listening port for mining connections
    #[serde(default = "default_pool_port")]
    pub port: u16,
}

impl Default for PoolConfig {
    fn default() -> Self {
        Self {
            bin: default_pool_bin(),
            port: default_pool_port(),
        }
    }
}

fn default_pool_bin() -> String {
    "pool_sv2".to_string()
}

fn default_pool_port() -> u16 {
    34255
}

/// JDS configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JdsConfig {
    /// Path to JDS binary
    #[serde(default = "default_jds_bin")]
    pub bin: String,

    /// Listening port
    #[serde(default = "default_jds_port")]
    pub port: u16,
}

impl Default for JdsConfig {
    fn default() -> Self {
        Self {
            bin: default_jds_bin(),
            port: default_jds_port(),
        }
    }
}

fn default_jds_bin() -> String {
    "jd_server".to_string()
}

fn default_jds_port() -> u16 {
    34264
}

/// Template Provider configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateProviderConfig {
    /// Path to template provider binary
    #[serde(default = "default_tp_bin")]
    pub bin: String,

    /// Listening port
    #[serde(default = "default_tp_port")]
    pub port: u16,
}

impl Default for TemplateProviderConfig {
    fn default() -> Self {
        Self {
            bin: default_tp_bin(),
            port: default_tp_port(),
        }
    }
}

fn default_tp_bin() -> String {
    "sv2-tp".to_string()
}

fn default_tp_port() -> u16 {
    8442
}

/// ehash-jdc configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JdcConfig {
    /// Path to ehash-jdc binary
    #[serde(default = "default_jdc_bin")]
    pub bin: String,

    /// Listening port for downstream connections
    #[serde(default = "default_jdc_port")]
    pub port: u16,

    /// Whether to require ehash from downstream
    #[serde(default)]
    pub require_ehash: bool,
}

impl Default for JdcConfig {
    fn default() -> Self {
        Self {
            bin: default_jdc_bin(),
            port: default_jdc_port(),
            require_ehash: false,
        }
    }
}

fn default_jdc_bin() -> String {
    "jd_client_sv2".to_string()
}

fn default_jdc_port() -> u16 {
    34265
}

/// ehash-translator configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslatorConfig {
    /// Path to ehash-translator binary
    #[serde(default = "default_translator_bin")]
    pub bin: String,

    /// Listening port for SV1 miners
    #[serde(default = "default_translator_port")]
    pub port: u16,

    /// Default hpub for miners without one in username
    #[serde(default)]
    pub default_hpub: Option<String>,
}

impl Default for TranslatorConfig {
    fn default() -> Self {
        Self {
            bin: default_translator_bin(),
            port: default_translator_port(),
            default_hpub: None,
        }
    }
}

fn default_translator_bin() -> String {
    "translator_sv2".to_string()
}

fn default_translator_port() -> u16 {
    3333
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = DevConfig::default();
        assert_eq!(config.bitcoind.rpc_port, 18443);
        assert_eq!(config.pool.port, 34255);
        assert_eq!(config.translator.port, 3333);
    }

    #[test]
    fn test_logs_dir() {
        let config = DevConfig::default();
        assert!(config.logs_dir().ends_with("logs"));
    }

    #[test]
    fn test_parse_empty_toml() {
        let config: DevConfig = toml::from_str("").unwrap();
        assert_eq!(config.bitcoind.rpc_port, 18443);
    }
}
