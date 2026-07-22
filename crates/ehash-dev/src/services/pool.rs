//! SV2 Pool service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{Service, find_binary, write_config_file};
use crate::config::PoolConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;
use crate::test_keys::{
    TEST_AUTHORITY_PUBLIC_KEY, TEST_AUTHORITY_SECRET_KEY, TEST_COINBASE_ADDRESS,
};

/// SV2 Pool service from sv2-apps.
pub struct PoolService {
    config: PoolConfig,
    data_dir: PathBuf,
    /// Bitcoin data directory (contains regtest/node.sock for IPC)
    bitcoin_data_dir: PathBuf,
}

impl PoolService {
    /// Creates a new pool service.
    pub fn new(config: PoolConfig, data_dir: PathBuf, bitcoin_data_dir: PathBuf) -> Self {
        Self {
            config,
            data_dir,
            bitcoin_data_dir,
        }
    }

    async fn write_pool_config(&self) -> anyhow::Result<PathBuf> {
        let config_content = format!(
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
version = 30
network = "regtest"
data_dir = "{bitcoin_data_dir}"
fee_threshold = 0
min_interval = 5
"#,
            pub_key = TEST_AUTHORITY_PUBLIC_KEY,
            sec_key = TEST_AUTHORITY_SECRET_KEY,
            port = self.config.port,
            coinbase = TEST_COINBASE_ADDRESS,
            bitcoin_data_dir = self.bitcoin_data_dir.display(),
        );

        write_config_file(&self.data_dir, "pool", &config_content).await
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

        info!("Pool started on port {}", self.config.port);
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        poll_tcp_port(self.name(), "127.0.0.1", self.config.port, timeout).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.port)
    }
}
