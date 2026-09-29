//! Configuration for the development environment.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use rand::Rng;
use serde::{Deserialize, Serialize};
use tracing::info;

/// Development environment configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevConfig {
    /// Base directory for all data (logs, state, etc.)
    /// Defaults to a unique temp directory per run to avoid lock file issues.
    #[serde(default = "default_data_dir")]
    pub data_dir: PathBuf,

    /// Whether the data_dir was explicitly set by the user (not auto-generated).
    /// When true, ports are derived deterministically from the data_dir path.
    #[serde(skip)]
    pub data_dir_is_user_specified: bool,

    /// Path to symlink for easy log access (defaults to .ehash-dev in cwd)
    #[serde(default = "default_link_dir")]
    pub link_dir: PathBuf,

    /// Bitcoin Core configuration
    #[serde(default)]
    pub bitcoind: BitcoindConfig,

    /// Pool configuration
    #[serde(default)]
    pub pool: PoolConfig,

    /// JDS configuration
    #[serde(default)]
    pub jds: JdsConfig,

    /// ehash-jdc configuration
    #[serde(default)]
    pub jdc: JdcConfig,

    /// ehash-translator configuration
    #[serde(default)]
    pub translator: TranslatorConfig,

    /// Mujina miner configuration
    #[serde(default)]
    pub mujina: MujinaConfig,

    /// ehash-mint configuration
    #[serde(default)]
    pub ehash_mint: EhashMintConfig,

    /// LND configuration (Lightning channel partner)
    #[serde(default)]
    pub lnd: LndConfig,

    /// CLN configuration (BOLT12 paying node for keyset rotation testing)
    #[serde(default)]
    pub cln: ClnConfig,

    /// Run in solo mining mode: skip pool and JDS; JDC connects directly to Bitcoin Core IPC
    /// and sends BlockFoundReport to the mint when a block is found at network difficulty.
    #[serde(default)]
    pub solo_mode: bool,
}

impl Default for DevConfig {
    fn default() -> Self {
        Self {
            data_dir: default_data_dir(),
            data_dir_is_user_specified: false,
            link_dir: default_link_dir(),
            bitcoind: BitcoindConfig::default(),
            pool: PoolConfig::default(),
            jds: JdsConfig::default(),
            jdc: JdcConfig::default(),
            translator: TranslatorConfig::default(),
            mujina: MujinaConfig::default(),
            ehash_mint: EhashMintConfig::default(),
            lnd: LndConfig::default(),
            cln: ClnConfig::default(),
            solo_mode: false,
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

    /// Creates a symlink from link_dir to data_dir for easy access.
    ///
    /// This allows `tail -f .ehash-dev/logs/bitcoind.log` to work regardless
    /// of which temp directory is being used for the current run.
    pub fn create_symlink(&self) -> anyhow::Result<()> {
        // Remove existing symlink or directory
        if self.link_dir.exists() || self.link_dir.is_symlink() {
            if self.link_dir.is_symlink() {
                std::fs::remove_file(&self.link_dir)?;
            } else if self.link_dir.is_dir() {
                // Remove stale directory from old runs so we can create fresh symlink
                info!("Removing stale directory: {}", self.link_dir.display());
                std::fs::remove_dir_all(&self.link_dir)?;
            }
        }

        // Create symlink: link_dir -> data_dir
        #[cfg(unix)]
        std::os::unix::fs::symlink(&self.data_dir, &self.link_dir)?;

        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(&self.data_dir, &self.link_dir)?;

        info!(
            "Created symlink: {} -> {}",
            self.link_dir.display(),
            self.data_dir.display()
        );

        Ok(())
    }

    /// Allocates ports for all services.
    ///
    /// When `data_dir_is_user_specified` is true, ports are derived deterministically
    /// from the data directory path hash. This allows the same ports to be used
    /// across restarts when using a persistent data directory.
    ///
    /// When `data_dir_is_user_specified` is false (auto-generated temp dir),
    /// ports are allocated dynamically using the portalloc crate.
    ///
    /// Note: Pool and JDC connect to bitcoin-node via IPC socket.
    pub fn allocate_ports(&mut self) -> anyhow::Result<()> {
        // Count how many ports we need
        // bitcoind: rpc + p2p + p2p_localhost + zmq_block + zmq_tx = 5
        // pool: 1
        // jds: 1
        // jdc: 1
        // translator: 1
        // ehash_mint: sv2 + http + ldk_p2p + ldk_web = 4
        // lnd: listen + rpc + rest = 3
        // cln: listen = 1
        // Total: 17 ports

        let base_port = if self.data_dir_is_user_specified {
            // Derive deterministic port from data_dir path hash
            // Use port range 10000-60000 to avoid privileged ports and common services
            let port = Self::deterministic_port_from_path(&self.data_dir);
            info!(
                "Using deterministic port range starting at {} (derived from data_dir)",
                port
            );
            port
        } else {
            let port = portalloc::port_alloc(17)?;
            info!("Allocated dynamic port range starting at {}", port);
            port
        };

        // Bitcoind ports
        if self.bitcoind.rpc_port == 0 || self.bitcoind.rpc_port == default_bitcoind_rpc_port() {
            self.bitcoind.rpc_port = base_port;
        }
        if self.bitcoind.p2p_port == 0 || self.bitcoind.p2p_port == default_bitcoind_p2p_port() {
            self.bitcoind.p2p_port = base_port + 1;
        }
        // base_port + 2 is reserved for bitcoin-node's automatic localhost P2P bind (p2p_port + 1)
        if self.bitcoind.zmq_block_port == 0
            || self.bitcoind.zmq_block_port == default_zmq_block_port()
        {
            self.bitcoind.zmq_block_port = base_port + 3;
        }
        if self.bitcoind.zmq_tx_port == 0 || self.bitcoind.zmq_tx_port == default_zmq_tx_port() {
            self.bitcoind.zmq_tx_port = base_port + 4;
        }

        // Service ports
        if self.pool.port == 0 || self.pool.port == default_pool_port() {
            self.pool.port = base_port + 5;
        }
        if self.jds.port == 0 || self.jds.port == default_jds_port() {
            self.jds.port = base_port + 6;
        }
        if self.jdc.port == 0 || self.jdc.port == default_jdc_port() {
            self.jdc.port = base_port + 7;
        }
        if self.translator.port == 0 || self.translator.port == default_translator_port() {
            self.translator.port = base_port + 8;
        }

        // ehash-mint ports
        if self.ehash_mint.sv2_port == 0
            || self.ehash_mint.sv2_port == default_ehash_mint_sv2_port()
        {
            self.ehash_mint.sv2_port = base_port + 9;
        }
        if self.ehash_mint.http_port == 0
            || self.ehash_mint.http_port == default_ehash_mint_http_port()
        {
            self.ehash_mint.http_port = base_port + 10;
        }
        if self.ehash_mint.ldk_p2p_port == 0
            || self.ehash_mint.ldk_p2p_port == default_ldk_p2p_port()
        {
            self.ehash_mint.ldk_p2p_port = base_port + 11;
        }
        if self.ehash_mint.ldk_web_port == 0
            || self.ehash_mint.ldk_web_port == default_ldk_web_port()
        {
            self.ehash_mint.ldk_web_port = base_port + 12;
        }

        // LND ports
        if self.lnd.listen_port == 0 || self.lnd.listen_port == default_lnd_listen_port() {
            self.lnd.listen_port = base_port + 13;
        }
        if self.lnd.rpc_port == 0 || self.lnd.rpc_port == default_lnd_rpc_port() {
            self.lnd.rpc_port = base_port + 14;
        }
        if self.lnd.rest_port == 0 || self.lnd.rest_port == default_lnd_rest_port() {
            self.lnd.rest_port = base_port + 15;
        }

        // CLN port
        if self.cln.port == 0 || self.cln.port == default_cln_port() {
            self.cln.port = base_port + 16;
        }

        info!(
            "Ports allocated: rpc={}, p2p={}, zmq_block={}, zmq_tx={}, pool={}, jds={}, jdc={}, translator={}, mint_sv2={}, mint_http={}, ldk_p2p={}, ldk_web={}, lnd_listen={}, lnd_rpc={}, lnd_rest={}, cln={}",
            self.bitcoind.rpc_port,
            self.bitcoind.p2p_port,
            self.bitcoind.zmq_block_port,
            self.bitcoind.zmq_tx_port,
            self.pool.port,
            self.jds.port,
            self.jdc.port,
            self.translator.port,
            self.ehash_mint.sv2_port,
            self.ehash_mint.http_port,
            self.ehash_mint.ldk_p2p_port,
            self.ehash_mint.ldk_web_port,
            self.lnd.listen_port,
            self.lnd.rpc_port,
            self.lnd.rest_port,
            self.cln.port
        );

        Ok(())
    }

    /// Derives a deterministic base port from a path.
    ///
    /// Uses the path's hash to generate a port in the range 10000-59988
    /// (leaving room for 12 consecutive ports without exceeding 60000).
    fn deterministic_port_from_path(path: &PathBuf) -> u16 {
        let mut hasher = DefaultHasher::new();
        // Use the canonical path if possible, otherwise the original
        let path_to_hash = path.canonicalize().unwrap_or_else(|_| path.clone());
        path_to_hash.hash(&mut hasher);
        let hash = hasher.finish();

        // Map hash to port range 10000-59983 (50000 possible base ports)
        // This leaves room for 17 consecutive ports (base_port + 16 = max 60000)
        const MIN_PORT: u16 = 10000;
        const MAX_BASE_PORT: u16 = 59983;
        const PORT_RANGE: u16 = MAX_BASE_PORT - MIN_PORT;

        MIN_PORT + ((hash % PORT_RANGE as u64) as u16)
    }
}

/// Generates a unique temp directory path for each run.
///
/// This approach (inspired by Fedimint's devimint) avoids lock file issues
/// since each run gets a fresh directory. Format: /tmp/ehash-dev-{pid}-{random}
fn default_data_dir() -> PathBuf {
    std::env::var("EHASH_DEV_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let pid = std::process::id();
            let suffix: String = rand::rng()
                .sample_iter(&rand::distr::Alphanumeric)
                .take(6)
                .map(char::from)
                .collect();
            std::env::temp_dir().join(format!("ehash-dev-{}-{}", pid, suffix))
        })
}

fn default_link_dir() -> PathBuf {
    PathBuf::from(".ehash-dev")
}

/// Bitcoin Core configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BitcoindConfig {
    /// Path to bitcoin-node binary (multiprocess build with IPC support)
    #[serde(default = "default_bitcoind_bin")]
    pub bin: String,

    /// RPC port
    #[serde(default = "default_bitcoind_rpc_port")]
    pub rpc_port: u16,

    /// P2P port
    #[serde(default = "default_bitcoind_p2p_port")]
    pub p2p_port: u16,

    /// ZMQ port for raw block notifications (for Lightning/future integrations)
    #[serde(default = "default_zmq_block_port")]
    pub zmq_block_port: u16,

    /// ZMQ port for raw transaction notifications
    #[serde(default = "default_zmq_tx_port")]
    pub zmq_tx_port: u16,

    /// RPC user
    #[serde(default = "default_rpc_user")]
    pub rpc_user: String,

    /// RPC password
    #[serde(default = "default_rpc_password")]
    pub rpc_password: String,

    /// Bitcoin Core IPC schema major version (30 or 31) that the pool and
    /// JDC template providers speak. Must match the bitcoin-node binary.
    #[serde(default = "default_bitcoind_ipc_version")]
    pub ipc_version: u8,
}

impl Default for BitcoindConfig {
    fn default() -> Self {
        Self {
            bin: default_bitcoind_bin(),
            rpc_port: default_bitcoind_rpc_port(),
            p2p_port: default_bitcoind_p2p_port(),
            zmq_block_port: default_zmq_block_port(),
            zmq_tx_port: default_zmq_tx_port(),
            rpc_user: default_rpc_user(),
            rpc_password: default_rpc_password(),
            ipc_version: default_bitcoind_ipc_version(),
        }
    }
}

/// Bitcoin Core IPC major version used unless configured: the flake ships
/// Bitcoin Core 31, which no longer serves the version 30 mining interface.
pub const DEFAULT_BITCOIN_CORE_IPC_VERSION: u8 = 31;

fn default_bitcoind_ipc_version() -> u8 {
    DEFAULT_BITCOIN_CORE_IPC_VERSION
}

fn default_bitcoind_bin() -> String {
    "bitcoin-node".to_string()
}

fn default_bitcoind_rpc_port() -> u16 {
    18443
}

fn default_bitcoind_p2p_port() -> u16 {
    18444
}

fn default_zmq_block_port() -> u16 {
    28332
}

fn default_zmq_tx_port() -> u16 {
    28333
}

fn default_rpc_user() -> String {
    "bitcoin".to_string()
}

fn default_rpc_password() -> String {
    "bitcoin".to_string()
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
///
/// The JDS runs embedded in the pool (sv2-apps v0.8+ `[jds]` section); only
/// its listen port is configurable. A legacy `bin` key is ignored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JdsConfig {
    /// Listening port of the pool's embedded JDS
    #[serde(default = "default_jds_port")]
    pub port: u16,
}

impl Default for JdsConfig {
    fn default() -> Self {
        Self {
            port: default_jds_port(),
        }
    }
}

fn default_jds_port() -> u16 {
    34264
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
    "ehash-jdc".to_string()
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
}

impl Default for TranslatorConfig {
    fn default() -> Self {
        Self {
            bin: default_translator_bin(),
            port: default_translator_port(),
        }
    }
}

fn default_translator_bin() -> String {
    "ehash-translator".to_string()
}

fn default_translator_port() -> u16 {
    3333
}

/// Mujina miner configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MujinaConfig {
    /// Path to mujina-minerd binary
    #[serde(default = "default_mujina_bin")]
    pub bin: String,

    /// Number of CPU mining threads
    #[serde(default = "default_mujina_threads")]
    pub threads: u32,

    /// Target share rate (shares per minute) for testing
    #[serde(default = "default_mujina_forced_rate")]
    pub forced_rate: u32,
}

impl Default for MujinaConfig {
    fn default() -> Self {
        Self {
            bin: default_mujina_bin(),
            threads: default_mujina_threads(),
            forced_rate: default_mujina_forced_rate(),
        }
    }
}

fn default_mujina_bin() -> String {
    "mujina-minerd".to_string()
}

fn default_mujina_threads() -> u32 {
    2
}

fn default_mujina_forced_rate() -> u32 {
    6
}

/// ehash-mint configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EhashMintConfig {
    /// Path to ehash-mint binary
    #[serde(default = "default_ehash_mint_bin")]
    pub bin: String,

    /// Sv2 listening port (receives share reports from JDC)
    #[serde(default = "default_ehash_mint_sv2_port")]
    pub sv2_port: u16,

    /// HTTP API port (Cashu mint API)
    #[serde(default = "default_ehash_mint_http_port")]
    pub http_port: u16,

    /// LDK P2P listening port (Lightning peer connections)
    #[serde(default = "default_ldk_p2p_port")]
    pub ldk_p2p_port: u16,

    /// LDK web UI port (for channel management)
    #[serde(default = "default_ldk_web_port")]
    pub ldk_web_port: u16,

    /// Whether to enable the mint (can be disabled for testing)
    #[serde(default = "default_ehash_mint_enabled")]
    pub enabled: bool,

    /// Override keyset melting expiry in blocks (None = mint default of 2016).
    /// Set to a small value (e.g. 5) in tests to trigger expiry quickly.
    #[serde(default)]
    pub melting_expiry_blocks: Option<u64>,

    /// Override keyset maintenance check interval in seconds (None = mint default of 60s).
    /// Set to a small value (e.g. 2) in tests so expiry is detected promptly.
    #[serde(default)]
    pub state_check_interval_secs: Option<u64>,

    /// Override coinbase maturity blocks (None = mint default of 100).
    /// Set to a small value (e.g. 20) in tests so the keyset reaches Melting quickly
    /// without needing 100 actual ChainTipUpdates (which requires many real blocks).
    #[serde(default)]
    pub coinbase_maturity_blocks: Option<u64>,

    /// Override difficulty-retarget keyset rotation (None = mint default of enabled).
    #[serde(default)]
    pub retarget_detection_enabled: Option<bool>,

    /// Override the epoch-boundary requirement for retarget detection
    /// (None = mint default of required).
    ///
    /// Regtest has `powNoRetargeting`, so nBits never changes and this never fires.
    /// Set to `false` in a test that fakes a retarget off a 2016-block boundary.
    #[serde(default)]
    pub retarget_require_epoch_boundary: Option<bool>,

    /// Override the chain-tip RPC poll interval in seconds (None = mint default of 600).
    /// Set to a small value in tests so a retarget is detected promptly.
    #[serde(default)]
    pub retarget_poll_interval_secs: Option<u64>,
}

impl Default for EhashMintConfig {
    fn default() -> Self {
        Self {
            bin: default_ehash_mint_bin(),
            sv2_port: default_ehash_mint_sv2_port(),
            http_port: default_ehash_mint_http_port(),
            ldk_p2p_port: default_ldk_p2p_port(),
            ldk_web_port: default_ldk_web_port(),
            enabled: default_ehash_mint_enabled(),
            melting_expiry_blocks: None,
            state_check_interval_secs: None,
            coinbase_maturity_blocks: None,
            retarget_detection_enabled: None,
            retarget_require_epoch_boundary: None,
            retarget_poll_interval_secs: None,
        }
    }
}

fn default_ehash_mint_bin() -> String {
    "ehash-mint".to_string()
}

fn default_ehash_mint_sv2_port() -> u16 {
    34266
}

fn default_ehash_mint_http_port() -> u16 {
    8092
}

fn default_ldk_p2p_port() -> u16 {
    9735
}

fn default_ldk_web_port() -> u16 {
    8093
}

fn default_ehash_mint_enabled() -> bool {
    true
}

/// LND configuration (Lightning channel partner for testing).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LndConfig {
    /// Path to lnd binary
    #[serde(default = "default_lnd_bin")]
    pub bin: String,

    /// P2P listening port
    #[serde(default = "default_lnd_listen_port")]
    pub listen_port: u16,

    /// gRPC port
    #[serde(default = "default_lnd_rpc_port")]
    pub rpc_port: u16,

    /// REST API port
    #[serde(default = "default_lnd_rest_port")]
    pub rest_port: u16,

    /// Whether to enable LND (can be disabled)
    #[serde(default = "default_lnd_enabled")]
    pub enabled: bool,
}

impl Default for LndConfig {
    fn default() -> Self {
        Self {
            bin: default_lnd_bin(),
            listen_port: default_lnd_listen_port(),
            rpc_port: default_lnd_rpc_port(),
            rest_port: default_lnd_rest_port(),
            enabled: default_lnd_enabled(),
        }
    }
}

fn default_lnd_bin() -> String {
    "lnd".to_string()
}

fn default_lnd_listen_port() -> u16 {
    9736
}

fn default_lnd_rpc_port() -> u16 {
    10009
}

fn default_lnd_rest_port() -> u16 {
    8080
}

fn default_lnd_enabled() -> bool {
    true
}

/// CLN (Core Lightning) configuration for BOLT12 payment testing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClnConfig {
    /// Path to lightningd binary
    #[serde(default = "default_cln_bin")]
    pub bin: String,

    /// Path to lightning-cli binary
    #[serde(default = "default_cln_cli_bin")]
    pub cli_bin: String,

    /// P2P listening port
    #[serde(default = "default_cln_port")]
    pub port: u16,

    /// Whether to enable CLN (only needed for BOLT12 tests)
    #[serde(default = "default_cln_enabled")]
    pub enabled: bool,
}

impl Default for ClnConfig {
    fn default() -> Self {
        Self {
            bin: default_cln_bin(),
            cli_bin: default_cln_cli_bin(),
            port: default_cln_port(),
            enabled: default_cln_enabled(),
        }
    }
}

fn default_cln_bin() -> String {
    "lightningd".to_string()
}

fn default_cln_cli_bin() -> String {
    "lightning-cli".to_string()
}

fn default_cln_port() -> u16 {
    9737
}

fn default_cln_enabled() -> bool {
    false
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

    #[test]
    fn test_default_data_dir_is_temp() {
        let config = DevConfig::default();
        // Should be in temp directory with pid and random suffix
        let data_dir_str = config.data_dir.to_string_lossy();
        assert!(data_dir_str.contains("ehash-dev-"));
        assert!(config.data_dir.starts_with(std::env::temp_dir()));
    }

    #[test]
    fn test_default_link_dir() {
        let config = DevConfig::default();
        assert_eq!(config.link_dir, PathBuf::from(".ehash-dev"));
    }
}
