//! Bitcoin Core (regtest) service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{Service, find_binary};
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
        // Ensure data directory exists
        tokio::fs::create_dir_all(&self.data_dir).await?;

        let data_dir_arg = format!("-datadir={}", self.data_dir.to_string_lossy());
        let rpc_port_arg = format!("-rpcport={}", self.config.rpc_port);
        let p2p_port_arg = format!("-port={}", self.config.p2p_port);
        let rpc_user_arg = format!("-rpcuser={}", self.config.rpc_user);
        let rpc_password_arg = format!("-rpcpassword={}", self.config.rpc_password);

        // Use bitcoin-node for IPC support (required by sv2-tp)
        // bitcoin-node is the multiprocess node daemon that exposes IPC
        // Note: wallet RPCs are not available in bitcoin-node - use generatetoaddress
        // with a static address for regtest block generation
        let bin = find_binary("bitcoin-node", &self.config.bin);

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
            "-ipcbind=unix", // Enable IPC for sv2-tp
        ];

        manager.spawn(self.name(), &bin, args, &[], None).await?;

        info!(
            "Bitcoin Core (bitcoin-node) started on RPC port {} (data_dir: {})",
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

/// Static regtest address for coinbase rewards.
/// This is a valid P2WPKH address for regtest that we use since bitcoin-node
/// doesn't include wallet RPCs. The private key is not needed since we're
/// just using this for regtest block generation.
/// Address derived from a well-known test private key.
const REGTEST_COINBASE_ADDRESS: &str = "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080";

/// Generates initial blocks using bitcoin-cli.
/// Uses a static regtest address since bitcoin-node (IPC) doesn't support wallet RPCs.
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

    let count_str = count.to_string();

    // Generate blocks to a static regtest address
    // We don't need the private key since this is just for regtest dev environment
    let output = Command::new("bitcoin-cli")
        .args([
            "-regtest",
            &data_dir_arg,
            &rpc_port_arg,
            &rpc_user_arg,
            &rpc_password_arg,
            "generatetoaddress",
            &count_str,
            REGTEST_COINBASE_ADDRESS,
        ])
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("generatetoaddress failed: {}", stderr);
    }

    info!(
        "Generated {} blocks to address {}",
        count, REGTEST_COINBASE_ADDRESS
    );
    Ok(())
}
