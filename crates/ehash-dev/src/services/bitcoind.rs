//! Bitcoin Core (regtest) service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{find_binary, Service};
use crate::config::BitcoindConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;

/// Bitcoin Core service running in regtest mode.
pub struct BitcoindService {
    config: BitcoindConfig,
    data_dir: PathBuf,
}

impl BitcoindService {
    /// Creates a new bitcoind service.
    pub fn new(config: BitcoindConfig, data_dir: PathBuf) -> Self {
        Self { config, data_dir }
    }

    /// Returns the RPC URL.
    pub fn rpc_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.config.rpc_port)
    }

    /// Returns the RPC auth string.
    pub fn rpc_auth(&self) -> String {
        format!("{}:{}", self.config.rpc_user, self.config.rpc_password)
    }
}

#[async_trait]
impl Service for BitcoindService {
    fn name(&self) -> &str {
        "bitcoind"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("bitcoind", &self.config.bin);

        // Ensure data directory exists
        tokio::fs::create_dir_all(&self.data_dir).await?;

        let data_dir_arg = format!("-datadir={}", self.data_dir.to_string_lossy());
        let rpc_port_arg = format!("-rpcport={}", self.config.rpc_port);
        let p2p_port_arg = format!("-port={}", self.config.p2p_port);
        let rpc_user_arg = format!("-rpcuser={}", self.config.rpc_user);
        let rpc_password_arg = format!("-rpcpassword={}", self.config.rpc_password);

        let args: &[&str] = &[
            "-regtest",
            "-daemon=0",
            "-server=1",
            "-txindex=1",
            "-fallbackfee=0.00001",
            "-blockfilterindex=1",
            "-peerblockfilters=1",
            &data_dir_arg,
            &rpc_port_arg,
            &p2p_port_arg,
            &rpc_user_arg,
            &rpc_password_arg,
            "-rpcallowip=127.0.0.1",
            "-rpcbind=127.0.0.1",
        ];

        manager
            .spawn(self.name(), &bin, args, &[], None)
            .await?;

        info!(
            "Bitcoin Core started on RPC port {} (data_dir: {})",
            self.config.rpc_port,
            self.data_dir.display()
        );

        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        poll_tcp_port(self.name(), "127.0.0.1", self.config.rpc_port, timeout).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.rpc_port)
    }
}

/// Generates initial blocks using bitcoin-cli.
pub async fn generate_blocks(
    bitcoind_config: &BitcoindConfig,
    data_dir: &PathBuf,
    count: u32,
) -> anyhow::Result<()> {
    use tokio::process::Command;

    let data_dir_arg = format!("-datadir={}", data_dir.to_string_lossy());
    let rpc_port_arg = format!("-rpcport={}", bitcoind_config.rpc_port);
    let rpc_user_arg = format!("-rpcuser={}", bitcoind_config.rpc_user);
    let rpc_password_arg = format!("-rpcpassword={}", bitcoind_config.rpc_password);

    // First create a wallet if it doesn't exist
    let output = Command::new("bitcoin-cli")
        .args([
            "-regtest",
            &data_dir_arg,
            &rpc_port_arg,
            &rpc_user_arg,
            &rpc_password_arg,
            "createwallet",
            "default",
        ])
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Ignore "wallet already exists" error
        if !stderr.contains("already exists") {
            tracing::warn!("createwallet: {}", stderr);
        }
    }

    // Get a new address
    let output = Command::new("bitcoin-cli")
        .args([
            "-regtest",
            &data_dir_arg,
            &rpc_port_arg,
            &rpc_user_arg,
            &rpc_password_arg,
            "getnewaddress",
        ])
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("getnewaddress failed: {}", stderr);
    }

    let address = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let count_str = count.to_string();

    // Generate blocks
    let output = Command::new("bitcoin-cli")
        .args([
            "-regtest",
            &data_dir_arg,
            &rpc_port_arg,
            &rpc_user_arg,
            &rpc_password_arg,
            "generatetoaddress",
            &count_str,
            &address,
        ])
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("generatetoaddress failed: {}", stderr);
    }

    info!("Generated {} blocks to address {}", count, address);
    Ok(())
}
