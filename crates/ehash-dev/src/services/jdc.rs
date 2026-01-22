//! ehash-jdc service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{find_binary, write_config_file, Service};
use crate::config::JdcConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;
use crate::test_keys::{
    test_authority_public_key_hex, TEST_AUTHORITY_PUBLIC_KEY, TEST_COINBASE_ADDRESS,
};

/// ehash-jdc service.
pub struct JdcService {
    config: JdcConfig,
    data_dir: PathBuf,
    pool_port: u16,
    jds_port: u16,
    /// Bitcoin data directory (contains regtest/node.sock for IPC)
    bitcoin_data_dir: PathBuf,
    /// ehash-mint Sv2 port (for share reporting)
    mint_sv2_port: Option<u16>,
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
            mint_sv2_port: None,
        }
    }

    /// Creates a new JDC service with ehash-mint integration.
    pub fn with_mint(mut self, mint_sv2_port: u16) -> Self {
        self.mint_sv2_port = Some(mint_sv2_port);
        self
    }

    async fn write_jdc_config(&self) -> anyhow::Result<PathBuf> {
        // Build the ehash_mint section if configured
        let ehash_mint_section = match self.mint_sv2_port {
            Some(port) => format!(
                r#"
# ehash-mint integration for ecash token issuance
[ehash_mint]
enabled = true
address = "127.0.0.1"
port = {port}
authority_pubkey = "{pub_key}"
"#,
                port = port,
                pub_key = test_authority_public_key_hex()
            ),
            None => String::new(),
        };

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
{ehash_mint_section}"#,
            port = self.config.port,
            pool_port = self.pool_port,
            jds_port = self.jds_port,
            pub_key = TEST_AUTHORITY_PUBLIC_KEY,
            bitcoin_data_dir = self.bitcoin_data_dir.display(),
            coinbase = TEST_COINBASE_ADDRESS,
            ehash_mint_section = ehash_mint_section,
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
