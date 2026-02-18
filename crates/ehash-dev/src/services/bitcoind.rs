//! Bitcoin Core (regtest) service.
//!
//! This service manages a bitcoin-node instance (multiprocess build with IPC support)
//! for the ehash development environment. It uses a bitcoin.conf configuration file
//! similar to devimint for easier management and feature parity.
//!
//! Lock file handling: Each ehash-dev run uses a unique temp directory (like Fedimint's
//! devimint), so lock files are never a problem - there's no stale lock to clean up.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{Service, find_binary};
use crate::config::BitcoindConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;

/// Bitcoin Core configuration template (feature parity with devimint's bitcoin.conf)
const BITCOIN_CONF_TEMPLATE: &str = r#"# Bitcoin Core configuration for ehash-dev
# Auto-generated - do not edit manually

regtest=1
server=1
daemon=0
txindex=1
blockfilterindex=1
peerblockfilters=1
fallbackfee=0.0004

# RPC configuration
rpcuser={rpc_user}
rpcpassword={rpc_password}
rpcallowip=127.0.0.1
rpcworkqueue=1024
rpcthreads=64

# ZMQ notifications (for Lightning/future integrations)
zmqpubrawblock=tcp://127.0.0.1:{zmq_block_port}
zmqpubrawtx=tcp://127.0.0.1:{zmq_tx_port}

# Workaround for LND compatibility
# https://github.com/lightningnetwork/lnd/issues/9053#issuecomment-2408658986
deprecatedrpc=warnings

[regtest]
port={p2p_port}
rpcport={rpc_port}
rpcbind=127.0.0.1:{rpc_port}
"#;

/// Static regtest address for coinbase rewards.
/// This is a valid P2WPKH address for regtest that we use since bitcoin-node
/// doesn't include wallet RPCs. The private key is not needed since we're
/// just using this for regtest block generation.
const REGTEST_COINBASE_ADDRESS: &str = "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080";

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

    /// Returns the RPC URL with authentication.
    pub fn rpc_url(&self) -> String {
        format!(
            "http://{}:{}@127.0.0.1:{}",
            self.config.rpc_user, self.config.rpc_password, self.config.rpc_port
        )
    }

    /// Returns the RPC auth string.
    pub fn rpc_auth(&self) -> String {
        format!("{}:{}", self.config.rpc_user, self.config.rpc_password)
    }

    /// Writes the bitcoin.conf configuration file.
    async fn write_bitcoin_conf(&self) -> anyhow::Result<PathBuf> {
        let conf = BITCOIN_CONF_TEMPLATE
            .replace("{rpc_user}", &self.config.rpc_user)
            .replace("{rpc_password}", &self.config.rpc_password)
            .replace("{rpc_port}", &self.config.rpc_port.to_string())
            .replace("{p2p_port}", &self.config.p2p_port.to_string())
            .replace("{zmq_block_port}", &self.config.zmq_block_port.to_string())
            .replace("{zmq_tx_port}", &self.config.zmq_tx_port.to_string());

        let conf_path = self.data_dir.join("bitcoin.conf");
        tokio::fs::write(&conf_path, conf).await?;

        info!("Wrote bitcoin.conf to {}", conf_path.display());
        Ok(conf_path)
    }

    /// Wait for bitcoind RPC to respond to getblockchaininfo.
    /// This ensures bitcoind is fully initialized including ZMQ sockets.
    async fn wait_rpc_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        use crate::polling::{poll_until, DEFAULT_POLL_INTERVAL};
        use tokio::process::Command;

        let data_dir_arg = format!("-datadir={}", self.data_dir.to_string_lossy());
        let rpc_port_arg = format!("-rpcport={}", self.config.rpc_port);
        let rpc_user_arg = format!("-rpcuser={}", self.config.rpc_user);
        let rpc_password_arg = format!("-rpcpassword={}", self.config.rpc_password);

        poll_until(
            "bitcoind-rpc",
            || {
                let data_dir = data_dir_arg.clone();
                let rpc_port = rpc_port_arg.clone();
                let rpc_user = rpc_user_arg.clone();
                let rpc_password = rpc_password_arg.clone();
                async move {
                    Command::new("bitcoin-cli")
                        .args([
                            "-regtest",
                            &data_dir,
                            &rpc_port,
                            &rpc_user,
                            &rpc_password,
                            "getblockchaininfo",
                        ])
                        .output()
                        .await
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                }
            },
            DEFAULT_POLL_INTERVAL,
            timeout,
        )
        .await
    }
}

#[async_trait]
impl Service for BitcoindService {
    fn name(&self) -> &str {
        "bitcoind"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        // Ensure data directory exists
        // Note: Using unique temp directories per run, so no lock file cleanup needed
        tokio::fs::create_dir_all(&self.data_dir).await?;

        // Write bitcoin.conf configuration file
        self.write_bitcoin_conf().await?;

        // Use bitcoin-node for IPC support (required for direct template provider connection)
        // bitcoin-node is the multiprocess daemon that exposes IPC via Unix socket
        let bin = find_binary("bitcoin-node", &self.config.bin);

        let data_dir_arg = format!("-datadir={}", self.data_dir.to_string_lossy());

        // Minimal command-line args - most config is in bitcoin.conf
        let args: &[&str] = &[
            &data_dir_arg,
            "-ipcbind=unix", // Enable IPC socket for SV2 template provider
        ];

        manager.spawn(self.name(), &bin, args, &[], None).await?;

        info!(
            "Bitcoin Core (bitcoin-node) started with datadir: {}",
            self.data_dir.display()
        );
        info!(
            "  RPC: 127.0.0.1:{}, P2P: {}, ZMQ block: {}, ZMQ tx: {}",
            self.config.rpc_port,
            self.config.p2p_port,
            self.config.zmq_block_port,
            self.config.zmq_tx_port
        );

        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        // Wait for RPC port to accept connections
        poll_tcp_port(self.name(), "127.0.0.1", self.config.rpc_port, timeout).await?;

        // Wait for RPC to actually respond (ensures bitcoind is fully initialized,
        // including ZMQ sockets which are bound before RPC becomes responsive)
        self.wait_rpc_ready(timeout).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.rpc_port)
    }
}

/// Generates initial blocks using bitcoin-cli.
///
/// Uses a static regtest address since bitcoin-node (IPC build) doesn't support
/// wallet RPCs. This is sufficient for development/testing purposes.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rpc_url() {
        let config = BitcoindConfig {
            rpc_user: "testuser".to_string(),
            rpc_password: "testpass".to_string(),
            rpc_port: 18443,
            ..Default::default()
        };
        let service = BitcoindService::new(config, PathBuf::from("/tmp/test"));
        assert_eq!(
            service.rpc_url(),
            "http://testuser:testpass@127.0.0.1:18443"
        );
    }

    #[test]
    fn test_bitcoin_conf_template() {
        // Ensure the template has all required placeholders
        assert!(BITCOIN_CONF_TEMPLATE.contains("{rpc_user}"));
        assert!(BITCOIN_CONF_TEMPLATE.contains("{rpc_password}"));
        assert!(BITCOIN_CONF_TEMPLATE.contains("{rpc_port}"));
        assert!(BITCOIN_CONF_TEMPLATE.contains("{p2p_port}"));
        assert!(BITCOIN_CONF_TEMPLATE.contains("{zmq_block_port}"));
        assert!(BITCOIN_CONF_TEMPLATE.contains("{zmq_tx_port}"));
    }
}
