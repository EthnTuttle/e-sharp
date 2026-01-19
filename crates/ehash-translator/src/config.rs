//! Configuration for ehash-translator.

use serde::Deserialize;
use std::path::Path;

/// Complete configuration for ehash-translator.
///
/// The key difference from standard translator config is that ehash mode
/// requires `aggregate_channels = false` so each miner gets their own
/// upstream channel with their username (containing hpub) as `user_identity`.
#[derive(Debug, Deserialize, Clone)]
pub struct EhashTranslatorConfig {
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

    /// User identity for upstream connection.
    /// In ehash mode, this is typically empty - miner's username flows through instead.
    #[serde(default)]
    pub user_identity: String,

    /// Whether to aggregate all downstream connections into a single upstream channel.
    /// MUST be false for ehash mode - each miner needs their own channel to preserve
    /// their hpub identity.
    #[serde(default)]
    pub aggregate_channels: bool,

    /// Protocol extensions that the translator supports
    #[serde(default = "default_supported_extensions")]
    pub supported_extensions: Vec<u16>,

    /// Protocol extensions that the translator requires (pool must support these)
    #[serde(default)]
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

    /// Interval in seconds for sending keepalive jobs to downstream miners.
    /// Prevents SV1 miners from timing out when the upstream doesn't send new jobs frequently.
    /// Set to 0 to disable keepalive jobs.
    #[serde(default = "default_job_keepalive_interval")]
    pub job_keepalive_interval_secs: u16,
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

fn default_min_hashrate() -> f32 {
    100.0 // 100 GH/s
}

fn default_shares_per_minute() -> f32 {
    5.0
}

fn default_enable_vardiff() -> bool {
    true
}

fn default_job_keepalive_interval() -> u16 {
    30 // 30 seconds default
}

fn default_supported_extensions() -> Vec<u16> {
    vec![0x0003] // ehash extension - signals ehash support to upstream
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

        // Warn if aggregate_channels is true (not compatible with ehash)
        if self.aggregate_channels {
            tracing::warn!(
                "aggregate_channels=true is not recommended for ehash mode. \
                 Each miner should have their own channel to preserve hpub identity."
            );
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
aggregate_channels = false

[[upstreams]]
address = "pool.example.com"
port = 34255
authority_pubkey = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"
"#;

    #[test]
    fn test_parse_config() {
        let config: EhashTranslatorConfig = toml::from_str(TEST_CONFIG).unwrap();
        assert_eq!(config.downstream_port, 3333);
        assert!(!config.aggregate_channels);
        assert_eq!(config.upstreams.len(), 1);
        assert_eq!(config.upstreams[0].address, "pool.example.com");
    }

    #[test]
    fn test_default_extensions() {
        let config: EhashTranslatorConfig = toml::from_str(TEST_CONFIG).unwrap();
        // ehash extension should be supported by default
        assert!(config.supported_extensions.contains(&0x0003));
        // But not required (pool may not support it)
        assert!(config.required_extensions.is_empty());
    }

    #[test]
    fn test_validate_warns_on_aggregate() {
        let config_str = r#"
downstream_address = "0.0.0.0"
downstream_port = 3333
aggregate_channels = true

[[upstreams]]
address = "pool.example.com"
port = 34255
authority_pubkey = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"
"#;
        let config: EhashTranslatorConfig = toml::from_str(config_str).unwrap();
        // Validation should pass but warn (we can't easily test the warning in unit tests)
        assert!(config.validate().is_ok());
    }
}
