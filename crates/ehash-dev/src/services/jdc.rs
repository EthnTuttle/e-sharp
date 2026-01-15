//! ehash-jdc service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{find_binary, write_config_file, Service};
use crate::config::JdcConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;

/// ehash-jdc service.
pub struct JdcService {
    config: JdcConfig,
    data_dir: PathBuf,
    pool_port: u16,
    jds_port: u16,
    tp_port: u16,
}

impl JdcService {
    /// Creates a new JDC service.
    pub fn new(
        config: JdcConfig,
        data_dir: PathBuf,
        pool_port: u16,
        jds_port: u16,
        tp_port: u16,
    ) -> Self {
        Self {
            config,
            data_dir,
            pool_port,
            jds_port,
            tp_port,
        }
    }

    async fn write_jdc_config(&self) -> anyhow::Result<PathBuf> {
        let config_content = format!(
            r#"# ehash-jdc configuration for ehash-dev
listen_address = "0.0.0.0"
listen_port = {}

[ehash]
require_ehash_downstream = {}

[[upstreams]]
pool_address = "127.0.0.1"
pool_port = {}
jds_address = "127.0.0.1"
jds_port = {}
authority_pubkey = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"

[template_provider]
type = "sv2"
address = "127.0.0.1"
port = {}
public_key = "9bDuixKmZqAJnrmP746n8zU1wyAQRrus7th9dxnkPg6RzQvCnan"

[[coinbase_outputs]]
output_type = "P2PKH"
data = "mxbT2AibKjJD5KyWwHMf7CzDPDkVCYkzGz"
"#,
            self.config.port,
            self.config.require_ehash,
            self.pool_port,
            self.jds_port,
            self.tp_port,
        );

        write_config_file(&self.data_dir, "ehash-jdc", &config_content).await
    }
}

#[async_trait]
impl Service for JdcService {
    fn name(&self) -> &str {
        "ehash-jdc"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("ehash-jdc", &self.config.bin);
        let config_path = self.write_jdc_config().await?;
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
            "ehash-jdc started on port {} (require_ehash: {})",
            self.config.port, self.config.require_ehash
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
