//! Template Provider service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{find_binary, write_config_file, Service};
use crate::config::{BitcoindConfig, TemplateProviderConfig};
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;

/// Template Provider service from sv2-apps.
pub struct TemplateProviderService {
    config: TemplateProviderConfig,
    bitcoind_config: BitcoindConfig,
    data_dir: PathBuf,
}

impl TemplateProviderService {
    /// Creates a new template provider service.
    pub fn new(
        config: TemplateProviderConfig,
        bitcoind_config: BitcoindConfig,
        data_dir: PathBuf,
    ) -> Self {
        Self {
            config,
            bitcoind_config,
            data_dir,
        }
    }

    async fn write_tp_config(&self) -> anyhow::Result<PathBuf> {
        let config_content = format!(
            r#"# Template Provider configuration for ehash-dev
listening_address = "0.0.0.0:{}"
authority_public_key = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"
authority_secret_key = "8YVLDk97jmSWTNHzQBE3bEKU6BPfJz2xJfJxfZ3WJHCi"
cert_validity_sec = 3600

[bitcoin_rpc]
url = "http://127.0.0.1:{}"
user = "{}"
password = "{}"
"#,
            self.config.port,
            self.bitcoind_config.rpc_port,
            self.bitcoind_config.rpc_user,
            self.bitcoind_config.rpc_password,
        );

        write_config_file(&self.data_dir, "template-provider", &config_content).await
    }
}

#[async_trait]
impl Service for TemplateProviderService {
    fn name(&self) -> &str {
        "template-provider"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("template-provider", &self.config.bin);
        let config_path = self.write_tp_config().await?;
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

        info!("Template Provider started on port {}", self.config.port);
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        poll_tcp_port(self.name(), "127.0.0.1", self.config.port, timeout).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.port)
    }
}
