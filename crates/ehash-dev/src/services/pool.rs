//! SV2 Pool service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{Service, find_binary, write_config_file};
use crate::config::{PoolConfig, DEFAULT_BITCOIN_CORE_IPC_VERSION};
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;
use crate::test_keys::{
    TEST_AUTHORITY_PUBLIC_KEY, TEST_AUTHORITY_SECRET_KEY, TEST_COINBASE_ADDRESS,
};

/// SV2 Pool service from sv2-apps, with its embedded Job Declaration Server.
///
/// Since sv2-apps v0.8 the JDS is a library that the pool runs when its config
/// has a `[jds]` section; there is no standalone `jd_server` binary.
pub struct PoolService {
    config: PoolConfig,
    /// Listen port for the embedded JDS (the JDC's `jds_port`).
    jds_port: u16,
    data_dir: PathBuf,
    /// Bitcoin data directory (contains regtest/node.sock for IPC)
    bitcoin_data_dir: PathBuf,
    /// Bitcoin Core IPC schema major version.
    ipc_version: u8,
}

impl PoolService {
    /// Creates a new pool service.
    pub fn new(
        config: PoolConfig,
        jds_port: u16,
        data_dir: PathBuf,
        bitcoin_data_dir: PathBuf,
    ) -> Self {
        Self {
            config,
            jds_port,
            data_dir,
            bitcoin_data_dir,
            ipc_version: DEFAULT_BITCOIN_CORE_IPC_VERSION,
        }
    }

    /// Sets the Bitcoin Core IPC schema major version (30 or 31).
    pub fn with_ipc_version(mut self, version: u8) -> Self {
        self.ipc_version = version;
        self
    }

    async fn write_pool_config(&self) -> anyhow::Result<PathBuf> {
        write_config_file(&self.data_dir, "pool", &self.pool_config_toml()).await
    }

    /// Renders the pool TOML config (including the embedded `[jds]` section).
    pub(crate) fn pool_config_toml(&self) -> String {
        format!(
            r#"# Pool configuration for ehash-dev
authority_public_key = "{pub_key}"
authority_secret_key = "{sec_key}"
cert_validity_sec = 3600
listen_address = "0.0.0.0:{port}"

# Regtest coinbase reward address
coinbase_reward_script = "addr({coinbase})"

# Pool configuration
server_id = 1
pool_signature = "ehash-dev Pool"
shares_per_minute = 6.0
share_batch_size = 10

# Protocol extensions (none required for dev)
supported_extensions = []
required_extensions = []

# Developer mode - skips share PoW validation (for testing with simulated miners)
developer_mode = true
developer_mode_warning_interval_mins = 5

# Connect directly to bitcoin-node via IPC (no sv2-tp needed)
[template_provider_type.BitcoinCoreIpc]
version = {ipc_version}
network = "regtest"
data_dir = "{bitcoin_data_dir}"
fee_threshold = 0
min_interval = 5

# Embedded Job Declaration Server. Authority keys, cert_validity_sec and
# coinbase_reward_script are inherited from the pool config above.
[jds]
listen_address = "127.0.0.1:{jds_port}"
supported_extensions = []
required_extensions = []
"#,
            pub_key = TEST_AUTHORITY_PUBLIC_KEY,
            sec_key = TEST_AUTHORITY_SECRET_KEY,
            port = self.config.port,
            coinbase = TEST_COINBASE_ADDRESS,
            bitcoin_data_dir = self.bitcoin_data_dir.display(),
            jds_port = self.jds_port,
            ipc_version = self.ipc_version,
        )
    }
}

#[async_trait]
impl Service for PoolService {
    fn name(&self) -> &str {
        "pool"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("pool", &self.config.bin);
        let config_path = self.write_pool_config().await?;
        let config_path_str = config_path.to_string_lossy().to_string();

        manager
            .spawn(self.name(), &bin, &["-c", &config_path_str], &[], None)
            .await?;

        info!(
            "Pool started on port {} (embedded JDS on port {})",
            self.config.port, self.jds_port
        );
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        let deadline = tokio::time::Instant::now() + timeout;
        poll_tcp_port(self.name(), "127.0.0.1", self.config.port, timeout).await?;
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        poll_tcp_port("pool-jds", "127.0.0.1", self.jds_port, remaining).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_config_has_embedded_jds_on_configured_port() {
        let pool = PoolService::new(
            PoolConfig::default(),
            45678,
            PathBuf::from("/tmp/data"),
            PathBuf::from("/tmp/bitcoin"),
        );
        let parsed: toml::Value = toml::from_str(&pool.pool_config_toml()).unwrap();

        assert_eq!(
            parsed["jds"]["listen_address"].as_str(),
            Some("127.0.0.1:45678")
        );
        // The embedded JDS needs the IPC template provider.
        assert_eq!(
            parsed["template_provider_type"]["BitcoinCoreIpc"]["version"].as_integer(),
            Some(i64::from(DEFAULT_BITCOIN_CORE_IPC_VERSION))
        );
        // Shared JDS fields come from the top-level pool config.
        assert!(parsed.get("authority_public_key").is_some());
        assert!(parsed.get("coinbase_reward_script").is_some());
    }

    #[test]
    fn pool_config_ipc_version_is_configurable() {
        let pool = PoolService::new(
            PoolConfig::default(),
            45678,
            PathBuf::from("/tmp/data"),
            PathBuf::from("/tmp/bitcoin"),
        )
        .with_ipc_version(30);
        let parsed: toml::Value = toml::from_str(&pool.pool_config_toml()).unwrap();
        assert_eq!(
            parsed["template_provider_type"]["BitcoinCoreIpc"]["version"].as_integer(),
            Some(30)
        );
    }
}
