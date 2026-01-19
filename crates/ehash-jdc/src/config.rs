//! Configuration for ehash-jdc.

use serde::Deserialize;
use std::path::Path;

/// Ehash-specific JDC configuration.
#[derive(Debug, Deserialize, Clone)]
pub struct EhashJdcConfig {
    /// Whether to require ehash pubkey from downstream miners.
    /// If true, miners without valid ehash pubkey will be rejected.
    /// If false, both ehash and non-ehash miners are supported.
    #[serde(default)]
    pub require_ehash_downstream: bool,
}

impl Default for EhashJdcConfig {
    fn default() -> Self {
        Self {
            require_ehash_downstream: false,
        }
    }
}

/// Complete configuration for ehash-jdc.
#[derive(Debug, Deserialize, Clone)]
pub struct EhashJdcFullConfig {
    /// Ehash-specific configuration
    #[serde(default)]
    pub ehash: EhashJdcConfig,

    /// Listening address for downstream connections
    pub listen_address: String,

    /// Listening port for downstream connections
    pub listen_port: u16,

    /// Upstream pool configurations
    pub upstreams: Vec<UpstreamConfig>,

    /// Template provider configuration
    pub template_provider: TemplateProviderConfig,

    /// Mining outputs (coinbase destination)
    pub coinbase_outputs: Vec<CoinbaseOutput>,

    /// User identity for upstream connection
    #[serde(default)]
    pub user_identity: String,

    /// Minimum supported SV2 protocol version
    #[serde(default = "default_min_version")]
    pub min_supported_version: u16,

    /// Maximum supported SV2 protocol version
    #[serde(default = "default_max_version")]
    pub max_supported_version: u16,

    /// Protocol extensions that the JDC supports
    #[serde(default = "default_supported_extensions")]
    pub supported_extensions: Vec<u16>,

    /// Protocol extensions that the JDC requires from downstream
    #[serde(default)]
    pub required_extensions: Vec<u16>,

    /// Certificate validity in seconds
    #[serde(default = "default_cert_validity")]
    pub cert_validity_sec: u64,
}

/// Upstream pool configuration.
#[derive(Debug, Deserialize, Clone)]
pub struct UpstreamConfig {
    /// Pool address (hostname or IP)
    pub pool_address: String,

    /// Pool port
    pub pool_port: u16,

    /// JDS (Job Declarator Server) address
    pub jds_address: String,

    /// JDS port
    pub jds_port: u16,

    /// Pool's authority public key (base58-encoded secp256k1)
    pub authority_pubkey: String,
}

/// Template provider configuration.
#[derive(Debug, Deserialize, Clone)]
#[serde(tag = "type")]
pub enum TemplateProviderConfig {
    /// SV2 Template Provider
    #[serde(rename = "sv2")]
    Sv2Tp {
        /// Template provider address
        address: String,
        /// Template provider port
        port: u16,
        /// Template provider public key (base58-encoded).
        /// If not provided, certificate verification is skipped (dev only).
        #[serde(default)]
        public_key: Option<String>,
    },
    /// Bitcoin Core IPC
    #[serde(rename = "bitcoin_core")]
    BitcoinCore {
        /// Bitcoin network (mainnet, testnet4, signet, regtest)
        network: String,
        /// Custom Bitcoin data directory. Uses OS default if not set.
        #[serde(default)]
        data_dir: Option<String>,
        /// Fee threshold
        #[serde(default)]
        fee_threshold: Option<f64>,
        /// Minimum interval between template updates (ms)
        #[serde(default)]
        min_interval_ms: Option<u64>,
    },
}

/// Coinbase output configuration.
#[derive(Debug, Deserialize, Clone)]
pub struct CoinbaseOutput {
    /// Output type (e.g., "P2PKH", "P2SH", "P2WPKH", "P2WSH")
    pub output_type: String,
    /// Value or recipient data
    pub data: String,
}

// Default value functions
fn default_min_version() -> u16 {
    2
}

fn default_max_version() -> u16 {
    2
}

fn default_supported_extensions() -> Vec<u16> {
    vec![0x0003] // ehash extension - signals ehash support to peers
}

fn default_cert_validity() -> u64 {
    3600 // 1 hour
}

impl EhashJdcFullConfig {
    /// Loads configuration from a TOML file.
    pub fn from_file(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path.as_ref())?;
        let config: Self = toml::from_str(&content)?;
        Ok(config)
    }

    /// Validates the configuration.
    pub fn validate(&self) -> anyhow::Result<()> {
        // Validate we have at least one upstream
        if self.upstreams.is_empty() {
            anyhow::bail!("At least one upstream must be configured");
        }

        // Validate at least one coinbase output
        if self.coinbase_outputs.is_empty() {
            anyhow::bail!("At least one coinbase output must be configured");
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_CONFIG: &str = r#"
listen_address = "0.0.0.0"
listen_port = 34265
user_identity = "test"

[ehash]
require_ehash_downstream = false

[[upstreams]]
pool_address = "pool.example.com"
pool_port = 34255
jds_address = "jds.example.com"
jds_port = 34264
authority_pubkey = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"

[template_provider]
type = "sv2"
address = "tp.example.com"
port = 8442
public_key = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"

[[coinbase_outputs]]
output_type = "P2PKH"
data = "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa"
"#;

    #[test]
    fn test_parse_config() {
        let config: EhashJdcFullConfig = toml::from_str(TEST_CONFIG).unwrap();
        assert_eq!(config.listen_port, 34265);
        assert!(!config.ehash.require_ehash_downstream);
        assert_eq!(config.upstreams.len(), 1);
        assert_eq!(config.upstreams[0].pool_address, "pool.example.com");
    }

    #[test]
    fn test_default_extensions() {
        let config: EhashJdcFullConfig = toml::from_str(TEST_CONFIG).unwrap();
        assert!(config.supported_extensions.contains(&0x0003)); // ehash extension
    }
}
