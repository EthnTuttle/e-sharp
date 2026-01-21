//! ehash-jdc service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{Service, find_binary, write_config_file};
use crate::config::JdcConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;
use crate::test_keys::{TEST_AUTHORITY_PUBLIC_KEY, TEST_COINBASE_ADDRESS};

/// ehash-jdc service.
pub struct JdcService {
    config: JdcConfig,
    data_dir: PathBuf,
    pool_port: u16,
    jds_port: u16,
    /// Bitcoin data directory (contains regtest/node.sock for IPC)
    bitcoin_data_dir: PathBuf,
}

impl JdcService {
    /// Creates a new JDC service.
    pub fn new(
        config: JdcConfig,
        data_dir: PathBuf,
        pool_port: u16,
        jds_port: u16,
        bitcoin_data_dir: PathBuf,
    ) -> Self {
        Self {
            config,
            data_dir,
            pool_port,
            jds_port,
            bitcoin_data_dir,
        }
    }

    async fn write_jdc_config(&self) -> anyhow::Result<PathBuf> {
        // Note: The [ehash] section with ehash_mint connection will be added once
        // the JDC fork is updated to support sending EhashShareReport messages.
        // For now, JDC runs in standard mode without mint integration.
        let config_content = format!(
            r#"# ehash-jdc configuration for ehash-dev
listen_address = "0.0.0.0"
listen_port = {port}
user_identity = "ehash-dev-jdc"

[[upstreams]]
pool_address = "127.0.0.1"
pool_port = {pool_port}
jds_address = "127.0.0.1"
jds_port = {jds_port}
authority_pubkey = "{pub_key}"

# Connect directly to bitcoin-node via IPC (no sv2-tp needed)
[template_provider]
type = "bitcoin_core"
network = "regtest"
data_dir = "{bitcoin_data_dir}"

[[coinbase_outputs]]
output_type = "P2WPKH"
data = "{coinbase}"
"#,
            port = self.config.port,
            pool_port = self.pool_port,
            jds_port = self.jds_port,
            pub_key = TEST_AUTHORITY_PUBLIC_KEY,
            bitcoin_data_dir = self.bitcoin_data_dir.display(),
            coinbase = TEST_COINBASE_ADDRESS,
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

        let env = &[("RUST_LOG", "debug,h2=warn,hyper=warn,tower=warn")];
        manager
            .spawn(self.name(), &bin, &["-c", &config_path_str], env, None)
            .await?;

        info!("ehash-jdc started on port {}", self.config.port);
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        poll_tcp_port(self.name(), "127.0.0.1", self.config.port, timeout).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.port)
    }
}
