//! Configuration for the ehash-mint daemon.

use crate::bitcoin::BitcoinRpcConfig;
use crate::keyset::KeysetLifecycleConfig;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::PathBuf;

/// LDK Lightning node configuration.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LdkConfig {
    /// Enable LDK node for Lightning payments.
    #[serde(default)]
    pub enabled: bool,

    /// Storage directory for LDK node data.
    #[serde(default = "default_ldk_storage_dir")]
    pub storage_dir: PathBuf,

    /// Host to listen on for Lightning peer connections.
    #[serde(default = "default_ldk_listen_host")]
    pub listen_host: String,

    /// Port to listen on for Lightning peer connections.
    #[serde(default = "default_ldk_listen_port")]
    pub listen_port: u16,

    /// Optional web server port for LDK management UI.
    /// If None, no web server is started.
    pub web_port: Option<u16>,

    /// Network: "bitcoin", "testnet", "signet", "regtest".
    #[serde(default = "default_ldk_network")]
    pub network: String,

    /// Fee reserve percentage for Lightning payments.
    #[serde(default = "default_fee_percent")]
    pub fee_percent: f32,

    /// Minimum fee reserve in sats.
    #[serde(default = "default_min_fee")]
    pub min_fee: u64,
}

fn default_ldk_storage_dir() -> PathBuf {
    PathBuf::from("./ldk-data")
}

fn default_ldk_listen_host() -> String {
    "0.0.0.0".to_string()
}

fn default_ldk_listen_port() -> u16 {
    9735
}

fn default_ldk_network() -> String {
    "regtest".to_string()
}

fn default_fee_percent() -> f32 {
    0.01 // 1% fee reserve
}

fn default_min_fee() -> u64 {
    10 // 10 sats minimum
}

impl Default for LdkConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            storage_dir: default_ldk_storage_dir(),
            listen_host: default_ldk_listen_host(),
            listen_port: default_ldk_listen_port(),
            web_port: None,
            network: default_ldk_network(),
            fee_percent: default_fee_percent(),
            min_fee: default_min_fee(),
        }
    }
}

/// Main configuration structure for ehash-mint
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Settings {
    /// Sv2 listener configuration
    pub sv2: Sv2Config,

    /// Mint configuration
    pub mint: MintConfig,

    /// Database configuration
    pub database: DatabaseConfig,

    /// Bitcoin RPC configuration (optional, enables orphan detection)
    #[serde(default)]
    pub bitcoin_rpc: Option<BitcoinRpcConfig>,

    /// LDK Lightning node configuration (optional, enables melt payouts)
    #[serde(default)]
    pub ldk: Option<LdkConfig>,

    /// Keyset lifecycle configuration
    #[serde(default)]
    pub keyset: KeysetLifecycleConfig,

    /// Logging configuration
    #[serde(default)]
    pub logging: LoggingConfig,
}

/// Sv2 listener configuration
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Sv2Config {
    /// Host to listen on for Sv2 connections
    #[serde(default = "default_sv2_host")]
    pub listen_host: String,

    /// Port to listen on for Sv2 connections
    #[serde(default = "default_sv2_port")]
    pub listen_port: u16,

    /// Noise protocol authority public key (hex encoded)
    pub authority_public_key: String,

    /// Noise protocol authority secret key (hex encoded)
    pub authority_secret_key: String,
}

impl Sv2Config {
    /// Get the socket address for the Sv2 listener
    pub fn listen_address(&self) -> String {
        format!("{}:{}", self.listen_host, self.listen_port)
    }

    /// Parse the authority public key from hex
    pub fn authority_public_key_bytes(&self) -> Result<[u8; 32], crate::Error> {
        let bytes = hex::decode(&self.authority_public_key)
            .map_err(|e| crate::Error::InvalidPubkey(format!("Invalid hex: {}", e)))?;
        bytes.try_into().map_err(|_| {
            crate::Error::InvalidPubkey("Authority public key must be 32 bytes".to_string())
        })
    }

    /// Parse the authority secret key from hex
    pub fn authority_secret_key_bytes(&self) -> Result<[u8; 32], crate::Error> {
        let bytes = hex::decode(&self.authority_secret_key)
            .map_err(|e| crate::Error::InvalidPubkey(format!("Invalid hex: {}", e)))?;
        bytes.try_into().map_err(|_| {
            crate::Error::InvalidPubkey("Authority secret key must be 32 bytes".to_string())
        })
    }
}

fn default_sv2_host() -> String {
    "0.0.0.0".to_string()
}

fn default_sv2_port() -> u16 {
    34266
}

/// Mint configuration
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MintConfig {
    /// Host to listen on for HTTP API
    #[serde(default = "default_mint_host")]
    pub listen_host: String,

    /// Port to listen on for HTTP API
    #[serde(default = "default_mint_port")]
    pub listen_port: u16,

    /// Mint name
    #[serde(default = "default_mint_name")]
    pub name: String,

    /// Mint description
    #[serde(default = "default_mint_description")]
    pub description: String,

    /// Base reward in ehash tokens for a share at network difficulty
    #[serde(default = "default_base_reward")]
    pub base_reward: u64,

    /// Multiplier applied when a share finds a block
    #[serde(default = "default_block_bonus_multiplier")]
    pub block_bonus_multiplier: u64,

    /// Quote expiry time in seconds
    #[serde(default = "default_quote_expiry_secs")]
    pub quote_expiry_secs: u64,

    /// Optional explicit seed for CDK mint key derivation (hex-encoded 32 bytes).
    /// If not set, a seed is derived from the authority secret key using SHA-256
    /// domain separation (safe but less configurable).
    #[serde(default)]
    pub mint_seed: Option<String>,
}

impl MintConfig {
    /// Get the socket address for the HTTP API
    pub fn listen_address(&self) -> SocketAddr {
        format!("{}:{}", self.listen_host, self.listen_port)
            .parse()
            .expect("Invalid mint listen address")
    }

    /// Returns the 32-byte seed for CDK mint key derivation.
    /// If `mint_seed` is configured, uses that directly.
    /// Otherwise, derives a seed from the authority secret key using SHA-256 domain separation.
    pub fn seed_bytes(&self, sv2: &Sv2Config) -> Result<[u8; 32], crate::Error> {
        if let Some(ref hex_seed) = self.mint_seed {
            let bytes = hex::decode(hex_seed).map_err(|e| {
                crate::Error::InvalidPubkey(format!("Invalid mint_seed hex: {}", e))
            })?;
            bytes
                .try_into()
                .map_err(|_| crate::Error::InvalidPubkey("mint_seed must be 32 bytes".to_string()))
        } else {
            // Derive seed via SHA-256 domain separation from the authority secret key.
            // This ensures the CDK mint key is cryptographically separated from the
            // Sv2 Noise transport key even though they share the same source material.
            use sha2::{Digest, Sha256};
            let authority_bytes = sv2.authority_secret_key_bytes()?;
            let mut hasher = Sha256::new();
            hasher.update(b"ehash-mint-cdk-seed");
            hasher.update(&authority_bytes);
            Ok(hasher.finalize().into())
        }
    }
}

fn default_mint_host() -> String {
    "127.0.0.1".to_string()
}

fn default_mint_port() -> u16 {
    8092
}

fn default_mint_name() -> String {
    "Ehash Mint".to_string()
}

fn default_mint_description() -> String {
    "Mining share ecash - proof of work, proof of payment".to_string()
}

fn default_base_reward() -> u64 {
    1_000_000 // 1M ehash per share at network difficulty
}

fn default_block_bonus_multiplier() -> u64 {
    100 // 100x bonus for finding a block
}

fn default_quote_expiry_secs() -> u64 {
    86400 // 24 hours
}

/// Database configuration
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DatabaseConfig {
    /// Database type: "sqlite" or "postgres"
    #[serde(default = "default_db_type")]
    pub r#type: String,

    /// Path for SQLite database
    #[serde(default = "default_db_path")]
    pub path: PathBuf,

    /// Connection string for PostgreSQL (optional)
    pub connection_string: Option<String>,
}

fn default_db_type() -> String {
    "sqlite".to_string()
}

fn default_db_path() -> PathBuf {
    PathBuf::from("./ehash-mint.db")
}

/// Logging configuration
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct LoggingConfig {
    /// Log level
    #[serde(default = "default_log_level")]
    pub level: String,

    /// Output format: "text" or "json"
    #[serde(default = "default_log_format")]
    pub format: String,
}

fn default_log_level() -> String {
    "info".to_string()
}

fn default_log_format() -> String {
    "text".to_string()
}

impl Settings {
    /// Load settings from a configuration file
    pub fn from_file(path: &std::path::Path) -> Result<Self, config::ConfigError> {
        let settings = config::Config::builder()
            .add_source(config::File::from(path))
            .add_source(config::Environment::with_prefix("EHASH_MINT").separator("__"))
            .build()?;

        settings.try_deserialize()
    }

    /// Load settings with environment variable overrides
    pub fn from_env(path: &std::path::Path) -> Result<Self, config::ConfigError> {
        Self::from_file(path)
    }
}
