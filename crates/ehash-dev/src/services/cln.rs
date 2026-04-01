//! CLN (Core Lightning) service for BOLT12 payments testing.
//!
//! CLN is used as the paying node for BOLT12 offer payments to the
//! ehash-mint's embedded LDK node. This enables testing the keyset
//! rotation triggered by Lightning payments.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tokio::process::Command;
use tracing::{debug, info};

use super::{find_binary, Service};
use crate::config::{BitcoindConfig, ClnConfig};
use crate::process::ProcessManager;

/// CLN service (Core Lightning).
pub struct ClnService {
    config: ClnConfig,
    bitcoind_config: BitcoindConfig,
    data_dir: PathBuf,
}

impl ClnService {
    /// Creates a new CLN service.
    pub fn new(config: ClnConfig, bitcoind_config: BitcoindConfig, data_dir: PathBuf) -> Self {
        Self {
            config,
            bitcoind_config,
            data_dir,
        }
    }

    /// Returns the CLN lightning directory.
    pub fn cln_dir(&self) -> PathBuf {
        self.data_dir.join("cln")
    }

    /// Returns the path to the CLN Unix socket (for RPC).
    pub fn rpc_socket(&self) -> PathBuf {
        self.cln_dir().join("regtest/lightning-rpc")
    }

    /// Run lightning-cli with the given arguments.
    pub async fn run_cli(&self, args: &[&str]) -> anyhow::Result<std::process::Output> {
        let cln_dir = self.cln_dir();
        let bin = find_binary("lightning-cli", &self.config.cli_bin);
        let mut cmd = Command::new(&bin);
        cmd.arg(format!("--lightning-dir={}", cln_dir.display()))
            .arg("--network=regtest")
            .args(args);

        Ok(cmd.output().await?)
    }

    /// Get the node's public key (node_id).
    pub async fn get_node_id(&self) -> anyhow::Result<String> {
        let output = self.run_cli(&["getinfo"]).await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("lightning-cli getinfo failed: {}", stderr);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let info: serde_json::Value = serde_json::from_str(&stdout)?;
        let id = info["id"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("id not found in getinfo response"))?;

        Ok(id.to_string())
    }

    /// Get the node's P2P address (host:port).
    pub fn get_node_addr(&self) -> String {
        format!("127.0.0.1:{}", self.config.port)
    }

    /// Fund the CLN node by getting a new address and mining coinbase blocks to it.
    pub async fn fund_from_bitcoind(&self, bitcoind_data_dir: &PathBuf) -> anyhow::Result<()> {
        // Get a new CLN on-chain address
        let output = self.run_cli(&["newaddr"]).await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("lightning-cli newaddr failed: {}", stderr);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let result: serde_json::Value = serde_json::from_str(&stdout)?;
        // CLN 25+ returns p2tr (taproot) by default; older versions used bech32 (p2wpkh)
        let address = result["p2tr"]
            .as_str()
            .or_else(|| result["bech32"].as_str())
            .ok_or_else(|| anyhow::anyhow!("no address (p2tr/bech32) in newaddr response: {}", stdout))?
            .to_string();

        info!("CLN funding address: {}", address);

        let data_dir_arg = format!("-datadir={}", bitcoind_data_dir.display());
        let rpc_port_arg = format!("-rpcport={}", self.bitcoind_config.rpc_port);
        let rpc_user_arg = format!("-rpcuser={}", self.bitcoind_config.rpc_user);
        let rpc_password_arg = format!("-rpcpassword={}", self.bitcoind_config.rpc_password);

        // Mine 1 block to the CLN address
        let output = Command::new("bitcoin-cli")
            .args([
                "-regtest",
                &data_dir_arg,
                &rpc_port_arg,
                &rpc_user_arg,
                &rpc_password_arg,
                "generatetoaddress",
                "1",
                &address,
            ])
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("generatetoaddress failed: {}", stderr);
        }

        // Mine 100 more blocks for coinbase maturity
        let output = Command::new("bitcoin-cli")
            .args([
                "-regtest",
                &data_dir_arg,
                &rpc_port_arg,
                &rpc_user_arg,
                &rpc_password_arg,
                "generatetoaddress",
                "100",
                &address,
            ])
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("generatetoaddress (maturity) failed: {}", stderr);
        }

        info!("CLN funded via mining (coinbase maturity)");
        Ok(())
    }

    /// Connect CLN to a Lightning peer.
    pub async fn connect_peer(&self, pubkey: &str, host_port: &str) -> anyhow::Result<()> {
        let peer_addr = format!("{}@{}", pubkey, host_port);
        let output = self.run_cli(&["connect", &peer_addr]).await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("lightning-cli connect failed: {}", stderr);
        }
        info!("CLN connected to peer: {}", peer_addr);
        Ok(())
    }

    /// Wait for CLN to have spendable on-chain funds (polls listfunds).
    pub async fn wait_for_funds(&self, timeout: Duration) -> anyhow::Result<()> {
        let start = std::time::Instant::now();
        let poll_interval = Duration::from_secs(1);

        while start.elapsed() < timeout {
            if let Ok(output) = self.run_cli(&["listfunds"]).await {
                if output.status.success() {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&stdout) {
                        let has_funds = json["outputs"]
                            .as_array()
                            .map(|outputs| {
                                outputs.iter().any(|o| {
                                    o["status"].as_str() == Some("confirmed")
                                        && o["amount_msat"].as_u64().unwrap_or(0) > 0
                                })
                            })
                            .unwrap_or(false);
                        if has_funds {
                            info!("CLN has confirmed on-chain funds");
                            return Ok(());
                        }
                    }
                }
            }
            tokio::time::sleep(poll_interval).await;
        }

        anyhow::bail!("CLN did not get confirmed funds within {:?}", timeout)
    }

    /// Open a private (unannounced) channel to a peer.
    ///
    /// Uses `announce=false` so CLN automatically includes this channel as route_hints
    /// in bolt11 invoices, enabling LDK to route payments without gossip propagation.
    pub async fn open_channel(&self, pubkey: &str, sats: u64) -> anyhow::Result<()> {
        let sats_str = sats.to_string();
        // "normal" = default feerate, "false" = announce=false (private channel)
        let output = self.run_cli(&["fundchannel", pubkey, &sats_str, "normal", "false"]).await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            anyhow::bail!("lightning-cli fundchannel failed: {} {}", stderr, stdout);
        }
        info!("CLN opened channel to {} ({} sats)", pubkey, sats);
        Ok(())
    }

    /// Wait for the CLN channel to reach CHANNELD_NORMAL state.
    pub async fn wait_channel_active(&self, timeout: Duration) -> anyhow::Result<()> {
        let start = std::time::Instant::now();
        let poll_interval = Duration::from_secs(2);

        while start.elapsed() < timeout {
            // CLN 25+ uses listpeerchannels; older versions embed channels in listpeers
            if let Ok(output) = self.run_cli(&["listpeerchannels"]).await {
                if output.status.success() {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&stdout) {
                        if let Some(channels) = json["channels"].as_array() {
                            for channel in channels {
                                let state = channel["state"].as_str().unwrap_or("");
                                if state == "CHANNELD_NORMAL" {
                                    info!("CLN channel is active (CHANNELD_NORMAL)");
                                    return Ok(());
                                }
                                debug!("CLN channel state: {}", state);
                            }
                        }
                    }
                }
            }
            tokio::time::sleep(poll_interval).await;
        }

        anyhow::bail!("CLN channel did not reach CHANNELD_NORMAL within {:?}", timeout)
    }

    /// Pay a BOLT12 offer using `fetchinvoice` then `pay`.
    ///
    /// `amount_msat` is required for variable-amount offers; pass e.g. 1000 for 1 sat.
    pub async fn pay_bolt12_offer(&self, offer: &str, amount_msat: u64) -> anyhow::Result<()> {
        // Fetch a BOLT12 invoice from the offer
        // Variable-amount offers require an explicit amount_msat argument.
        let amount_str = amount_msat.to_string();
        let output = self.run_cli(&["fetchinvoice", offer, &amount_str]).await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            anyhow::bail!("lightning-cli fetchinvoice failed: {} {}", stderr, stdout);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let result: serde_json::Value = serde_json::from_str(&stdout)?;
        let invoice = result["invoice"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("invoice not found in fetchinvoice response: {}", stdout))?
            .to_string();

        info!(
            "Fetched BOLT12 invoice: {}...",
            &invoice[..invoice.len().min(40)]
        );

        // Pay the invoice
        let output = self.run_cli(&["pay", &invoice]).await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            anyhow::bail!("lightning-cli pay failed: {} {}", stderr, stdout);
        }

        info!("CLN paid BOLT12 offer successfully");
        Ok(())
    }
}

#[async_trait]
impl Service for ClnService {
    fn name(&self) -> &str {
        "cln"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let cln_dir = self.cln_dir();
        tokio::fs::create_dir_all(&cln_dir).await?;

        let bin = find_binary("lightningd", &self.config.bin);
        let cln_dir_str = cln_dir.to_string_lossy().to_string();

        let lightning_dir_arg = format!("--lightning-dir={}", cln_dir_str);
        let addr_arg = format!("--addr=0.0.0.0:{}", self.config.port);
        let btc_rpc_connect_arg =
            format!("--bitcoin-rpcconnect=127.0.0.1:{}", self.bitcoind_config.rpc_port);
        let btc_rpc_user_arg =
            format!("--bitcoin-rpcuser={}", self.bitcoind_config.rpc_user);
        let btc_rpc_password_arg =
            format!("--bitcoin-rpcpassword={}", self.bitcoind_config.rpc_password);

        let args: &[&str] = &[
            &lightning_dir_arg,
            "--network=regtest",
            &addr_arg,
            &btc_rpc_connect_arg,
            &btc_rpc_user_arg,
            &btc_rpc_password_arg,
            "--log-level=info",
            "--developer",
            "--dev-fast-gossip",
        ];

        let env: &[(&str, &str)] = &[];
        manager.spawn(self.name(), &bin, args, env, None).await?;

        info!("CLN started (p2p_port={})", self.config.port);
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        let start = std::time::Instant::now();
        let poll_interval = Duration::from_millis(500);

        while start.elapsed() < timeout {
            match self.run_cli(&["getinfo"]).await {
                Ok(output) if output.status.success() => {
                    debug!("CLN RPC is ready");
                    return Ok(());
                }
                Ok(output) => {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    debug!("CLN not ready yet: {}", stderr.trim());
                }
                Err(e) => {
                    debug!("CLN RPC check failed: {}", e);
                }
            }
            tokio::time::sleep(poll_interval).await;
        }

        anyhow::bail!("CLN did not become ready within {:?}", timeout)
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.port)
    }
}
