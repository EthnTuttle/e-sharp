//! ehash-translator service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{Service, find_binary, write_config_file};
use crate::config::TranslatorConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;
use crate::test_keys::{TEST_AUTHORITY_PUBLIC_KEY, TEST_EHASH_HPUB};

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
            .unwrap_or_else(|| TEST_EHASH_HPUB.to_string());

        let config_content = format!(
            r#"# ehash-translator configuration for ehash-dev
downstream_address = "0.0.0.0"
downstream_port = {port}
user_identity = ""
aggregate_channels = true
enable_vardiff = false

[ehash]
default_hpub = "{hpub}"

[[upstreams]]
address = "127.0.0.1"
port = {upstream_port}
authority_pubkey = "{pub_key}"
"#,
            port = self.config.port,
            hpub = default_hpub,
            upstream_port = self.upstream_port,
            pub_key = TEST_AUTHORITY_PUBLIC_KEY,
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

        let env = &[("RUST_LOG", "debug,h2=warn,hyper=warn,tower=warn")];
        manager
            .spawn(self.name(), &bin, &["-c", &config_path_str], env, None)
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
