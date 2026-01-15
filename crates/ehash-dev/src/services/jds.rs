//! Job Declarator Server service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{find_binary, write_config_file, Service};
use crate::config::JdsConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;

/// JDS service from sv2-apps.
pub struct JdsService {
    config: JdsConfig,
    data_dir: PathBuf,
    tp_port: u16,
}

impl JdsService {
    /// Creates a new JDS service.
    pub fn new(config: JdsConfig, data_dir: PathBuf, tp_port: u16) -> Self {
        Self {
            config,
            data_dir,
            tp_port,
        }
    }

    async fn write_jds_config(&self) -> anyhow::Result<PathBuf> {
        let config_content = format!(
            r#"# JDS configuration for ehash-dev
listening_address = "0.0.0.0:{}"
authority_public_key = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"
authority_secret_key = "8YVLDk97jmSWTNHzQBE3bEKU6BPfJz2xJfJxfZ3WJHCi"
cert_validity_sec = 3600
min_supported_version = 2
max_supported_version = 2

[template_provider]
address = "127.0.0.1:{}"
public_key = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"

[[coinbase_outputs]]
output_type = "P2PKH"
data = "mxbT2AibKjJD5KyWwHMf7CzDPDkVCYkzGz"
"#,
            self.config.port,
            self.tp_port,
        );

        write_config_file(&self.data_dir, "jds", &config_content).await
    }
}

#[async_trait]
impl Service for JdsService {
    fn name(&self) -> &str {
        "jds"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("jds", &self.config.bin);
        let config_path = self.write_jds_config().await?;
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

        info!("JDS started on port {}", self.config.port);
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        poll_tcp_port(self.name(), "127.0.0.1", self.config.port, timeout).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.port)
    }
}
