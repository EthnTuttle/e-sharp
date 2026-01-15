//! ehash-translator service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{find_binary, write_config_file, Service};
use crate::config::TranslatorConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;

/// ehash-translator service.
pub struct TranslatorService {
    config: TranslatorConfig,
    data_dir: PathBuf,
    upstream_port: u16,
}

impl TranslatorService {
    /// Creates a new translator service.
    pub fn new(config: TranslatorConfig, data_dir: PathBuf, upstream_port: u16) -> Self {
        Self {
            config,
            data_dir,
            upstream_port,
        }
    }

    async fn write_translator_config(&self) -> anyhow::Result<PathBuf> {
        // Use a default hpub if none configured
        let default_hpub = self
            .config
            .default_hpub
            .clone()
            .unwrap_or_else(|| {
                // Generator point in hpub format (for testing)
                "hpub1qy79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798".to_string()
            });

        let config_content = format!(
            r#"# ehash-translator configuration for ehash-dev
[ehash]
default_hpub = "{}"

[translator]
downstream_address = "0.0.0.0"
downstream_port = {}
upstream_address = "127.0.0.1"
upstream_port = {}
upstream_authority_pubkey = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"

min_supported_version = 2
max_supported_version = 2
supported_extensions = [3]
required_extensions = []
"#,
            default_hpub,
            self.config.port,
            self.upstream_port,
        );

        write_config_file(&self.data_dir, "ehash-translator", &config_content).await
    }
}

#[async_trait]
impl Service for TranslatorService {
    fn name(&self) -> &str {
        "ehash-translator"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("ehash-translator", &self.config.bin);
        let config_path = self.write_translator_config().await?;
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

        info!(
            "ehash-translator started on port {} (upstream: {})",
            self.config.port, self.upstream_port
        );
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        poll_tcp_port(self.name(), "127.0.0.1", self.config.port, timeout).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.port)
    }
}
