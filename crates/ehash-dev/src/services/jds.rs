//! Job Declarator Server service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{Service, find_binary, write_config_file};
use crate::config::{BitcoindConfig, JdsConfig};
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;
use crate::test_keys::{
    TEST_AUTHORITY_PUBLIC_KEY, TEST_AUTHORITY_SECRET_KEY, TEST_COINBASE_ADDRESS,
};

/// JDS service from sv2-apps.
pub struct JdsService {
    config: JdsConfig,
    bitcoind_config: BitcoindConfig,
    data_dir: PathBuf,
}

impl JdsService {
    /// Creates a new JDS service.
    pub fn new(config: JdsConfig, bitcoind_config: BitcoindConfig, data_dir: PathBuf) -> Self {
        Self {
            config,
            bitcoind_config,
            data_dir,
        }
    }

    async fn write_jds_config(&self) -> anyhow::Result<PathBuf> {
        let config_content = format!(
            r#"# JDS configuration for ehash-dev
full_template_mode_required = true

authority_public_key = "{pub_key}"
authority_secret_key = "{sec_key}"
cert_validity_sec = 3600

coinbase_reward_script = "addr({coinbase})"

listen_jd_address = "0.0.0.0:{port}"

# Bitcoin Core RPC for mempool access
core_rpc_url = "http://127.0.0.1"
core_rpc_port = {rpc_port}
core_rpc_user = "{rpc_user}"
core_rpc_pass = "{rpc_pass}"

[mempool_update_interval]
unit = "secs"
value = 1
"#,
            pub_key = TEST_AUTHORITY_PUBLIC_KEY,
            sec_key = TEST_AUTHORITY_SECRET_KEY,
            coinbase = TEST_COINBASE_ADDRESS,
            port = self.config.port,
            rpc_port = self.bitcoind_config.rpc_port,
            rpc_user = self.bitcoind_config.rpc_user,
            rpc_pass = self.bitcoind_config.rpc_password,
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
            .spawn(self.name(), &bin, &["-c", &config_path_str], &[], None)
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
