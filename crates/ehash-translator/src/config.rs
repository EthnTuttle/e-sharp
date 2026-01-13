//! Configuration for ehash-translator.

use serde::Deserialize;
use std::path::Path;

/// Ehash-specific configuration.
#[derive(Debug, Deserialize, Clone)]
pub struct EhashConfig {
    /// Default bech32-encoded hpub to use when miner doesn't provide one.
    pub default_hpub: String,
}

/// Complete configuration for ehash-translator.
///
/// This wraps the base translator config with ehash-specific settings.
#[derive(Debug, Deserialize, Clone)]
pub struct EhashTranslatorConfig {
    /// Ehash-specific configuration
    pub ehash: EhashConfig,

    /// Upstream pool connections
    pub upstreams: Vec<UpstreamConfig>,

    /// Address for downstream miners to connect
    pub downstream_address: String,

    /// Port for downstream miners to connect
    pub downstream_port: u16,

    /// Maximum supported SV2 protocol version
    #[serde(default = "default_max_version")]
    pub max_supported_version: u16,

    /// Minimum supported SV2 protocol version
    #[serde(default = "default_min_version")]
    pub min_supported_version: u16,

    /// Size of extranonce2 field for downstream connections
    #[serde(default = "default_extranonce2_size")]
    pub downstream_extranonce2_size: u16,

    /// User identity for upstream connection (empty string uses miner's identity)
    #[serde(default)]
    pub user_identity: String,

    /// Whether to aggregate all downstream connections into a single upstream channel
    #[serde(default)]
    pub aggregate_channels: bool,

    /// Protocol extensions that the translator supports
    #[serde(default = "default_supported_extensions")]
    pub supported_extensions: Vec<u16>,

    /// Protocol extensions that the translator requires (pool must support these)
    #[serde(default = "default_required_extensions")]
    pub required_extensions: Vec<u16>,

    /// Minimum hashrate expected from individual miners (GH/s)
    #[serde(default = "default_min_hashrate")]
    pub min_individual_miner_hashrate: f32,

    /// Target shares per minute for difficulty adjustment
    #[serde(default = "default_shares_per_minute")]
    pub shares_per_minute: f32,

    /// Whether to enable variable difficulty adjustment
    #[serde(default = "default_enable_vardiff")]
    pub enable_vardiff: bool,
}

/// Upstream pool configuration.
#[derive(Debug, Deserialize, Clone)]
pub struct UpstreamConfig {
    /// Pool address (hostname or IP)
    pub address: String,

    /// Pool port
    pub port: u16,

    /// Pool's authority public key (base58-encoded secp256k1)
    pub authority_pubkey: String,
}

// Default value functions
fn default_max_version() -> u16 {
    2
}

fn default_min_version() -> u16 {
    2
}

fn default_extranonce2_size() -> u16 {
    8
}

fn default_supported_extensions() -> Vec<u16> {
    vec![0x0003] // ehash extension
}

fn default_required_extensions() -> Vec<u16> {
    vec![0x0003] // require ehash support
}

fn default_min_hashrate() -> f32 {
    100.0 // 100 GH/s
}

fn default_shares_per_minute() -> f32 {
    5.0
}

fn default_enable_vardiff() -> bool {
    true
}

impl EhashTranslatorConfig {
    /// Loads configuration from a TOML file.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be read or parsed.
    pub fn from_file(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path.as_ref())?;
        let config: Self = toml::from_str(&content)?;
        Ok(config)
    }

    /// Validates the configuration.
    ///
    /// # Errors
    ///
    /// Returns an error if validation fails.
    pub fn validate(&self) -> anyhow::Result<()> {
        // Validate default_hpub is a valid bech32 pubkey
        ehash_core::EhashPubkey::from_bech32(&self.ehash.default_hpub)?;

        // Validate we have at least one upstream
        if self.upstreams.is_empty() {
            anyhow::bail!("At least one upstream must be configured");
        }

        // Validate upstream pubkeys
        for (i, upstream) in self.upstreams.iter().enumerate() {
            use std::str::FromStr;
            stratum_apps::key_utils::Secp256k1PublicKey::from_str(&upstream.authority_pubkey)
                .map_err(|e| {
                    anyhow::anyhow!("Invalid authority_pubkey for upstream {}: {}", i, e)
                })?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_CONFIG: &str = r#"
downstream_address = "0.0.0.0"
downstream_port = 3333
user_identity = ""
aggregate_channels = true

[ehash]
default_hpub = "hpub1qy79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798"

[[upstreams]]
address = "pool.example.com"
port = 34255
authority_pubkey = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"
"#;

    #[test]
    fn test_parse_config() {
        let config: EhashTranslatorConfig = toml::from_str(TEST_CONFIG).unwrap();
        assert_eq!(config.downstream_port, 3333);
        assert!(config.aggregate_channels);
        assert_eq!(config.upstreams.len(), 1);
        assert_eq!(config.upstreams[0].address, "pool.example.com");
    }

    #[test]
    fn test_default_extensions() {
        let config: EhashTranslatorConfig = toml::from_str(TEST_CONFIG).unwrap();
        assert!(config.supported_extensions.contains(&0x0003));
        assert!(config.required_extensions.contains(&0x0003));
    }
}
