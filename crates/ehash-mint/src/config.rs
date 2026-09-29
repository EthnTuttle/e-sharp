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

    /// Optional BIP39 mnemonic (space-separated words) backing the LDK node's
    /// wallet seed. When set, the node's on-chain wallet and node identity are
    /// deterministically derived from these words, so the mnemonic is a complete
    /// backup of the *on-chain* funds and node key (NOT channel state — that
    /// still requires backing up `storage_dir`).
    ///
    /// When unset, ldk-node auto-generates a random `keys_seed` file under
    /// `storage_dir` on first run; that seed is raw entropy and can never be
    /// exported as a mnemonic. Prefer setting this on a *fresh* node.
    ///
    /// Safety: changing this on a node that already has a `keys_seed` would
    /// silently switch to a different wallet/node identity and orphan funds —
    /// `create_ldk_node` refuses to start when the two disagree.
    #[serde(default)]
    pub mnemonic: Option<String>,

    /// Optional SOCKS5 proxy address (e.g. `"127.0.0.1:9050"` for a local Tor
    /// daemon) through which outbound connections to Tor v3 (`.onion`) peers are
    /// dialed. Clearnet peers continue to dial directly.
    ///
    /// Required if you want to connect to or open channels with `.onion` peers —
    /// without it, onion addresses are unreachable and the node refuses to start
    /// when an onion listening/announcement address is configured. This is
    /// outbound-dial only; it does not make the node reachable inbound over Tor.
    #[serde(default)]
    pub socks_proxy: Option<String>,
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
            enabled: true,
            storage_dir: default_ldk_storage_dir(),
            listen_host: default_ldk_listen_host(),
            listen_port: default_ldk_listen_port(),
            web_port: None,
            network: default_ldk_network(),
            fee_percent: default_fee_percent(),
            min_fee: default_min_fee(),
            mnemonic: None,
            socks_proxy: None,
        }
    }
}

/// LNURL-pay / Lightning Address configuration.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LnurlConfig {
    /// Enable LNURL-pay endpoints.
    #[serde(default)]
    pub enabled: bool,

    /// Username part of the Lightning Address (e.g. "mint" for mint@domain).
    #[serde(default = "default_lnurl_name")]
    pub name: String,

    /// Domain for the Lightning Address and callback URLs (e.g. "ln.virginiafreedom.tech").
    #[serde(default = "default_lnurl_domain")]
    pub domain: String,

    /// Minimum sendable amount in millisatoshis.
    #[serde(default = "default_lnurl_min_sendable")]
    pub min_sendable_msat: u64,

    /// Maximum sendable amount in millisatoshis.
    #[serde(default = "default_lnurl_max_sendable")]
    pub max_sendable_msat: u64,

    /// Maximum comment length allowed (0 = no comments accepted).
    #[serde(default = "default_lnurl_comment_allowed")]
    pub comment_allowed: u64,
}

fn default_lnurl_name() -> String {
    "mint".to_string()
}

fn default_lnurl_domain() -> String {
    "ln.virginiafreedom.tech".to_string()
}

fn default_lnurl_min_sendable() -> u64 {
    1_000 // 1 sat
}

fn default_lnurl_max_sendable() -> u64 {
    100_000_000_000 // 100k sats
}

fn default_lnurl_comment_allowed() -> u64 {
    255
}

impl Default for LnurlConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            name: default_lnurl_name(),
            domain: default_lnurl_domain(),
            min_sendable_msat: default_lnurl_min_sendable(),
            max_sendable_msat: default_lnurl_max_sendable(),
            comment_allowed: default_lnurl_comment_allowed(),
        }
    }
}

/// Boltz atomic swap configuration.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BoltzConfig {
    /// Enable Boltz swap endpoints.
    #[serde(default)]
    pub enabled: bool,

    /// Network: "mainnet" | "testnet" | "regtest".
    #[serde(default = "default_boltz_network")]
    pub network: String,

    /// Chain to claim/refund on: "liquid" or "bitcoin". Default: "liquid".
    #[serde(default = "default_boltz_claim_chain")]
    pub claim_chain: String,
}

fn default_boltz_network() -> String {
    "mainnet".to_string()
}

fn default_boltz_claim_chain() -> String {
    "liquid".to_string()
}

impl Default for BoltzConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            network: default_boltz_network(),
            claim_chain: default_boltz_claim_chain(),
        }
    }
}

/// Minimum length of the operator pair-token secret.
pub const MIN_PAIR_TOKEN_SECRET_LEN: usize = 32;

/// Iroh transport configuration.
#[derive(Clone, Default, Deserialize, Serialize)]
pub struct IrohConfig {
    /// Operator secret for `POST /v1/iroh/pair-token`. Callers must send it
    /// as `Authorization: Bearer <secret>`. At least 32 characters; generate
    /// one with `openssl rand -hex 32`.
    ///
    /// If neither this nor `pair_token_secret_file` is set, the pair-token
    /// route is not served at all.
    #[serde(default)]
    pub pair_token_secret: Option<String>,

    /// File holding the operator pair-token secret (surrounding whitespace is
    /// trimmed). Mutually exclusive with `pair_token_secret`.
    #[serde(default)]
    pub pair_token_secret_file: Option<PathBuf>,
}

impl std::fmt::Debug for IrohConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IrohConfig")
            .field(
                "pair_token_secret",
                &self.pair_token_secret.as_ref().map(|_| "<redacted>"),
            )
            .field("pair_token_secret_file", &self.pair_token_secret_file)
            .finish()
    }
}

impl IrohConfig {
    /// Resolve the operator pair-token secret.
    ///
    /// Returns `Ok(None)` when none is configured (the route stays unmounted)
    /// and an error when both sources are set, the file cannot be read, or the
    /// secret is shorter than [`MIN_PAIR_TOKEN_SECRET_LEN`].
    pub fn resolve_pair_token_secret(&self) -> Result<Option<String>, String> {
        let secret = match (&self.pair_token_secret, &self.pair_token_secret_file) {
            (Some(_), Some(_)) => {
                return Err(
                    "set only one of iroh.pair_token_secret and iroh.pair_token_secret_file"
                        .to_string(),
                )
            }
            (Some(secret), None) => secret.trim().to_string(),
            (None, Some(path)) => std::fs::read_to_string(path)
                .map_err(|e| {
                    format!(
                        "reading iroh.pair_token_secret_file {}: {e}",
                        path.display()
                    )
                })?
                .trim()
                .to_string(),
            (None, None) => return Ok(None),
        };
        if secret.len() < MIN_PAIR_TOKEN_SECRET_LEN {
            return Err(format!(
                "iroh pair-token secret must be at least {MIN_PAIR_TOKEN_SECRET_LEN} characters"
            ));
        }
        Ok(Some(secret))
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

    /// LNURL-pay / Lightning Address configuration (optional)
    #[serde(default)]
    pub lnurl: Option<LnurlConfig>,

    /// Boltz atomic swap configuration (optional, enables liquidity management)
    #[serde(default)]
    pub boltz: Option<BoltzConfig>,

    /// Iroh transport configuration (operator pairing secret)
    #[serde(default)]
    pub iroh: IrohConfig,

    /// Keyset lifecycle configuration
    #[serde(default)]
    pub keyset: KeysetLifecycleConfig,

    /// Difficulty tranche configuration.
    /// Defines the difficulty bands, per-band base rewards, and redemption weights.
    /// Defaults to a single tranche covering the full difficulty range.
    #[serde(default = "default_tranches")]
    pub tranches: Vec<TrancheConfig>,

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

    /// Maximum concurrent connections (DoS protection). Default: 4096.
    #[serde(default = "default_max_connections")]
    pub max_connections: u32,

    /// Noise handshake timeout in seconds (slowloris protection). Default: 30.
    #[serde(default = "default_handshake_timeout_secs")]
    pub handshake_timeout_secs: u64,

    /// Minimum difficulty_ratio for DoS protection.
    /// Shares below this are silently dropped at the listener before reaching the mint.
    /// Default: 1e-11 (BitAxe Gamma floor — excludes weaker devices).
    #[serde(default = "default_min_difficulty_ratio")]
    pub min_difficulty_ratio: f64,
}

impl Sv2Config {
    /// Get the socket address for the Sv2 listener
    pub fn listen_address(&self) -> String {
        format!("{}:{}", self.listen_host, self.listen_port)
    }

    /// Parse the authority public key from hex or Base58Check.
    /// Base58Check format: 2-byte LE version prefix (u16=1) + 32-byte x-only pubkey.
    pub fn authority_public_key_bytes(&self) -> Result<[u8; 32], crate::Error> {
        if let Ok(bytes) = hex::decode(&self.authority_public_key) {
            return bytes.try_into().map_err(|_| {
                crate::Error::InvalidPubkey("Authority public key must be 32 bytes".to_string())
            });
        }
        let decoded = bs58::decode(&self.authority_public_key)
            .with_check(None)
            .into_vec()
            .map_err(|e| crate::Error::InvalidPubkey(format!("Invalid key encoding: {}", e)))?;
        if decoded.len() == 34 && decoded[0] == 1 && decoded[1] == 0 {
            let mut out = [0u8; 32];
            out.copy_from_slice(&decoded[2..]);
            Ok(out)
        } else {
            Err(crate::Error::InvalidPubkey(
                "Authority public key must be 32-byte hex or Base58Check (version=1)".to_string(),
            ))
        }
    }

    /// Parse the authority secret key from hex or Base58Check.
    /// Base58Check format: raw 32-byte secret key.
    pub fn authority_secret_key_bytes(&self) -> Result<[u8; 32], crate::Error> {
        if let Ok(bytes) = hex::decode(&self.authority_secret_key) {
            return bytes.try_into().map_err(|_| {
                crate::Error::InvalidPubkey("Authority secret key must be 32 bytes".to_string())
            });
        }
        let decoded = bs58::decode(&self.authority_secret_key)
            .with_check(None)
            .into_vec()
            .map_err(|e| crate::Error::InvalidPubkey(format!("Invalid key encoding: {}", e)))?;
        decoded.try_into().map_err(|_| {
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

fn default_max_connections() -> u32 {
    4096
}

fn default_handshake_timeout_secs() -> u64 {
    30
}

fn default_min_difficulty_ratio() -> f64 {
    1e-11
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
    1_000 // 1k ehash per share at network difficulty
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

/// A difficulty tranche — one band in the tiered hashrate accounting system.
///
/// The mint operator configures an ordered array of tranches that partition the
/// `[0.0, 1.0]` difficulty ratio space. When a share arrives, its
/// `difficulty_ratio` (share_diff / network_diff) determines which tranche it
/// falls into, and thus which active keyset receives the issued tokens.
///
/// # Economic model
///
/// Each tranche has two key parameters that shape the economics:
///
/// - **`base_reward`**: Controls *supply density*. Lower values at higher tiers
///   mean fewer tokens are minted per unit of work — each token is "heavier."
///   This is supply compression: top-tier ehash is scarce.
///
/// - **`weight`**: Controls *redemption power*. At payout time, all tranches
///   draw from a single sat pool, but the pool is divided by weighted claims.
///   Higher weights give better per-ehash exchange rates.
///
/// # Example
///
/// ```toml
/// [[tranches]]
/// floor = 1e-10
/// ceiling = 1e-7
/// base_reward = 100         # max 100 tokens/share, high velocity
/// weight = 1
///
/// [[tranches]]
/// floor = 1.0
/// ceiling = 10.0
/// base_reward = 5           # max 5 tokens/share, scarce
/// weight = 10000
/// ```
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TrancheConfig {
    /// Minimum difficulty ratio (inclusive) for this band.
    /// Expressed as share_difficulty / network_difficulty.
    pub floor: f64,

    /// Maximum difficulty ratio (exclusive) for this band.
    pub ceiling: f64,

    /// Maximum ehash tokens per share in this band.
    /// The normalized position within the band [0.0, 1.0) is multiplied by
    /// this value. Lower values at higher tiers compress token supply.
    pub base_reward: u64,

    /// Redemption weight for weighted pool allocation at melt time.
    /// Higher weight = larger share of the sat pool per ehash token.
    pub weight: u64,
}

pub fn default_tranches() -> Vec<TrancheConfig> {
    vec![
        TrancheConfig { floor: 1e-10, ceiling: 1e-7, base_reward: 100, weight: 1 },
        TrancheConfig { floor: 1e-7, ceiling: 1e-4, base_reward: 50, weight: 10 },
        TrancheConfig { floor: 1e-4, ceiling: 1e-1, base_reward: 25, weight: 100 },
        TrancheConfig { floor: 1e-1, ceiling: 1.0, base_reward: 10, weight: 1000 },
        TrancheConfig { floor: 1.0, ceiling: 10.0, base_reward: 5, weight: 10000 },
    ]
}

impl TrancheConfig {
    /// Validate a set of tranche configs.
    /// Bands must be sorted by floor, non-overlapping, contiguous, and cover up to 1.0.
    pub fn validate(tranches: &[TrancheConfig]) -> Result<(), TrancheValidationError> {
        if tranches.is_empty() {
            return Err(TrancheValidationError::Empty);
        }

        for (i, t) in tranches.iter().enumerate() {
            if t.floor >= t.ceiling {
                return Err(TrancheValidationError::InvalidBand {
                    index: i,
                    floor: t.floor,
                    ceiling: t.ceiling,
                });
            }
            if t.base_reward == 0 {
                return Err(TrancheValidationError::ZeroBaseReward { index: i });
            }
            if t.weight == 0 {
                return Err(TrancheValidationError::ZeroWeight { index: i });
            }
        }

        for i in 1..tranches.len() {
            let prev_ceiling = tranches[i - 1].ceiling;
            let curr_floor = tranches[i].floor;
            if (curr_floor - prev_ceiling).abs() > f64::EPSILON {
                return Err(TrancheValidationError::Gap {
                    between: (i - 1, i),
                    prev_ceiling,
                    curr_floor,
                });
            }
        }

        let last_ceiling = tranches.last().unwrap().ceiling;
        if (last_ceiling - 1.0).abs() > f64::EPSILON && last_ceiling < 1.0 {
            return Err(TrancheValidationError::DoesNotCoverFull {
                last_ceiling,
            });
        }

        Ok(())
    }

    /// Find the tranche index for a given difficulty ratio.
    ///
    /// Returns `None` only when the ratio falls *below the lowest floor* (a
    /// legitimate sub-floor share). A ratio at or above the highest ceiling is
    /// clamped into the top tranche rather than returning `None` — otherwise the
    /// caller would misroute it to the sub-floor accumulator and over-issue.
    pub fn lookup(tranches: &[TrancheConfig], difficulty_ratio: f64) -> Option<usize> {
        if tranches.is_empty() {
            return None;
        }
        // At/above the top ceiling: belongs to the top (last) tranche.
        let last = tranches.len() - 1;
        if difficulty_ratio >= tranches[last].ceiling {
            return Some(last);
        }
        tranches
            .iter()
            .position(|t| difficulty_ratio >= t.floor && difficulty_ratio < t.ceiling)
    }
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum TrancheValidationError {
    #[error("Tranche config must have at least one entry")]
    Empty,

    #[error("Tranche {index}: floor ({floor}) must be less than ceiling ({ceiling})")]
    InvalidBand {
        index: usize,
        floor: f64,
        ceiling: f64,
    },

    #[error("Tranche {index}: base_reward must be > 0")]
    ZeroBaseReward { index: usize },

    #[error("Tranche {index}: weight must be > 0")]
    ZeroWeight { index: usize },

    #[error("Gap between tranches {0} and {1}: prev ceiling {prev_ceiling}, next floor {curr_floor}", .between.0, .between.1)]
    Gap {
        between: (usize, usize),
        prev_ceiling: f64,
        curr_floor: f64,
    },

    #[error("Tranches must cover up to 1.0, last ceiling is {last_ceiling}")]
    DoesNotCoverFull { last_ceiling: f64 },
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

#[cfg(test)]
mod iroh_config_tests {
    use super::*;

    #[test]
    fn no_secret_configured_resolves_to_none() {
        assert_eq!(IrohConfig::default().resolve_pair_token_secret(), Ok(None));
    }

    #[test]
    fn inline_secret_is_trimmed_and_length_checked() {
        let cfg = IrohConfig {
            pair_token_secret: Some(format!("  {}  ", "a".repeat(32))),
            pair_token_secret_file: None,
        };
        assert_eq!(cfg.resolve_pair_token_secret(), Ok(Some("a".repeat(32))));

        let short = IrohConfig {
            pair_token_secret: Some("short".to_string()),
            pair_token_secret_file: None,
        };
        assert!(short.resolve_pair_token_secret().is_err());
    }

    #[test]
    fn secret_file_is_read_and_both_sources_conflict() {
        let dir = std::env::temp_dir().join(format!(
            "ehash-mint-pair-secret-test-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pair_secret");
        std::fs::write(&path, format!("{}\n", "b".repeat(40))).unwrap();
        let cfg = IrohConfig {
            pair_token_secret: None,
            pair_token_secret_file: Some(path.clone()),
        };
        assert_eq!(cfg.resolve_pair_token_secret(), Ok(Some("b".repeat(40))));

        let both = IrohConfig {
            pair_token_secret: Some("c".repeat(32)),
            pair_token_secret_file: Some(path),
        };
        assert!(both.resolve_pair_token_secret().is_err());

        let missing = IrohConfig {
            pair_token_secret: None,
            pair_token_secret_file: Some(dir.join("absent")),
        };
        assert!(missing.resolve_pair_token_secret().is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn debug_redacts_the_secret() {
        let cfg = IrohConfig {
            pair_token_secret: Some("d".repeat(32)),
            pair_token_secret_file: None,
        };
        assert!(!format!("{cfg:?}").contains(&"d".repeat(32)));
    }
}
