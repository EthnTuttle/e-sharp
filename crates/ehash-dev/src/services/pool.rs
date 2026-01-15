//! SV2 Pool service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{find_binary, write_config_file, Service};
use crate::config::PoolConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;

/// SV2 Pool service from sv2-apps.
pub struct PoolService {
    config: PoolConfig,
    data_dir: PathBuf,
    tp_port: u16,
}

impl PoolService {
    /// Creates a new pool service.
    pub fn new(config: PoolConfig, data_dir: PathBuf, tp_port: u16) -> Self {
        Self {
            config,
            data_dir,
            tp_port,
        }
    }

    async fn write_pool_config(&self) -> anyhow::Result<PathBuf> {
        // Generate a key pair for the pool
        // In a real implementation, this would use proper key generation
        let config_content = format!(
            r#"# Pool configuration for ehash-dev
listening_address = "0.0.0.0:{}"
authority_public_key = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"
authority_secret_key = "8YVLDk97jmSWTNHzQBE3bEKU6BPfJz2xJfJxfZ3WJHCi"
cert_validity_sec = 3600
min_supported_version = 2
max_supported_version = 2

[template_provider]
address = "127.0.0.1:{}"
# Template Provider public key for noise encryption
public_key = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"

[[coinbase_outputs]]
output_type = "P2PKH"
data = "mxbT2AibKjJD5KyWwHMf7CzDPDkVCYkzGz"
"#,
            self.config.port,
            self.tp_port,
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
            .spawn(
                self.name(),
                &bin,
                &["-c", &config_path_str],
                &[],
                None,
            )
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
