//! LND service for Lightning channel partner.
//!
//! LND is used as a channel partner for the ehash-mint's embedded LDK node.
//! This allows testing Lightning payments in the development environment.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use async_trait::async_trait;
use tokio::process::Command;
use tracing::{debug, info};

use super::{find_binary, write_config_file, Service};
use crate::config::{BitcoindConfig, LndConfig};
use crate::polling::poll_file_exists;
use crate::process::ProcessManager;

/// LND configuration template.
const LND_CONF_TEMPLATE: &str = r#"# LND configuration for ehash-dev
# Auto-generated - do not edit manually

[Application Options]
listen=0.0.0.0:{listen_port}
rpclisten=0.0.0.0:{rpc_port}
restlisten=0.0.0.0:{rest_port}
noseedbackup=1
debuglevel=info
alias=ehash-dev-lnd

[Bitcoin]
bitcoin.active=1
bitcoin.regtest=1
bitcoin.node=bitcoind

[Bitcoind]
bitcoind.rpchost=127.0.0.1:{btc_rpc_port}
bitcoind.rpcuser={rpc_user}
bitcoind.rpcpass={rpc_password}
; Use RPC polling instead of ZMQ (bitcoin-node doesn't support ZMQ)
bitcoind.rpcpolling=true
bitcoind.blockpollinginterval=1s
bitcoind.txpollinginterval=1s

[protocol]
; Disable anchor channels — ldk-node rejects inbound anchor channels when its
; own anchor channel support is not configured (cdk-ldk-node uses ldk-node defaults
; which have anchors disabled). Use legacy commitment format instead.
protocol.no-anchors=true
"#;

/// LND service.
pub struct LndService {
    config: LndConfig,
    bitcoind_config: BitcoindConfig,
    data_dir: PathBuf,
}

impl LndService {
    /// Creates a new LND service.
    pub fn new(config: LndConfig, bitcoind_config: BitcoindConfig, data_dir: PathBuf) -> Self {
        Self {
            config,
            bitcoind_config,
            data_dir,
        }
    }

    /// Returns the LND data directory.
    pub fn lnd_dir(&self) -> PathBuf {
        self.data_dir.join("lnd")
    }

    /// Returns the path to the TLS certificate.
    pub fn tls_cert_path(&self) -> PathBuf {
        self.lnd_dir().join("tls.cert")
    }

    /// Returns the path to the admin macaroon.
    pub fn macaroon_path(&self) -> PathBuf {
        self.lnd_dir()
            .join("data/chain/bitcoin/regtest/admin.macaroon")
    }

    async fn write_lnd_config(&self) -> anyhow::Result<PathBuf> {
        let config_content = LND_CONF_TEMPLATE
            .replace("{listen_port}", &self.config.listen_port.to_string())
            .replace("{rpc_port}", &self.config.rpc_port.to_string())
            .replace("{rest_port}", &self.config.rest_port.to_string())
            .replace("{btc_rpc_port}", &self.bitcoind_config.rpc_port.to_string())
            .replace("{rpc_user}", &self.bitcoind_config.rpc_user)
            .replace("{rpc_password}", &self.bitcoind_config.rpc_password);

        write_config_file(&self.data_dir, "lnd", &config_content).await
    }
}

#[async_trait]
impl Service for LndService {
    fn name(&self) -> &str {
        "lnd"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        // Create LND data directory
        let lnd_dir = self.lnd_dir();
        tokio::fs::create_dir_all(&lnd_dir).await?;

        let bin = find_binary("lnd", &self.config.bin);
        let config_path = self.write_lnd_config().await?;
        let config_path_str = config_path.to_string_lossy().to_string();
        let lnd_dir_str = lnd_dir.to_string_lossy().to_string();

        let args: &[&str] = &[
            &format!("--configfile={}", config_path_str),
            &format!("--lnddir={}", lnd_dir_str),
        ];

        let env = &[("HOME", lnd_dir_str.as_str())];
        manager.spawn(self.name(), &bin, args, env, None).await?;

        info!(
            "LND started (listen={}, rpc={}, rest={})",
            self.config.listen_port, self.config.rpc_port, self.config.rest_port
        );
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        // Wait for TLS certificate to exist
        debug!("Waiting for LND TLS certificate...");
        poll_file_exists(self.name(), &self.tls_cert_path(), timeout).await?;

        // Wait for macaroon to exist
        debug!("Waiting for LND admin macaroon...");
        poll_file_exists(self.name(), &self.macaroon_path(), timeout).await?;

        // Wait for LND to respond to getinfo
        debug!("Waiting for LND RPC to be ready...");
        self.wait_for_rpc(timeout).await?;

        Ok(())
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.rpc_port)
    }
}

impl LndService {
    /// Wait for LND RPC to respond to getinfo.
    async fn wait_for_rpc(&self, timeout: Duration) -> anyhow::Result<()> {
        let start = std::time::Instant::now();
        let poll_interval = Duration::from_millis(500);

        while start.elapsed() < timeout {
            match self.run_lncli(&["getinfo"]).await {
                Ok(output) if output.status.success() => {
                    debug!("LND RPC is ready");
                    return Ok(());
                }
                Ok(output) => {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    debug!("LND not ready yet: {}", stderr.trim());
                }
                Err(e) => {
                    debug!("LND RPC check failed: {}", e);
                }
            }
            tokio::time::sleep(poll_interval).await;
        }

        anyhow::bail!("LND RPC did not become ready within {:?}", timeout)
    }

    /// Run lncli with the given arguments.
    pub async fn run_lncli(&self, args: &[&str]) -> anyhow::Result<std::process::Output> {
        let lnd_dir = self.lnd_dir();
        let mut cmd = Command::new("lncli");
        cmd.arg("--network=regtest")
            .arg(format!("--lnddir={}", lnd_dir.display()))
            .arg(format!("--rpcserver=127.0.0.1:{}", self.config.rpc_port))
            .args(args);

        Ok(cmd.output().await?)
    }

    /// Get the node's public key.
    pub async fn get_pubkey(&self) -> anyhow::Result<String> {
        let output = self.run_lncli(&["getinfo"]).await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("lncli getinfo failed: {}", stderr);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        // Parse JSON to get identity_pubkey
        let info: serde_json::Value = serde_json::from_str(&stdout)?;
        let pubkey = info["identity_pubkey"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("identity_pubkey not found in getinfo response"))?;

        Ok(pubkey.to_string())
    }

    /// Get a new on-chain address.
    pub async fn get_new_address(&self) -> anyhow::Result<String> {
        let output = self.run_lncli(&["newaddress", "p2wkh"]).await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("lncli newaddress failed: {}", stderr);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let result: serde_json::Value = serde_json::from_str(&stdout)?;
        let address = result["address"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("address not found in newaddress response"))?;

        Ok(address.to_string())
    }

    /// Check if LND is synced to chain.
    pub async fn is_synced(&self) -> anyhow::Result<bool> {
        let output = self.run_lncli(&["getinfo"]).await?;
        if !output.status.success() {
            return Ok(false);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let info: serde_json::Value = serde_json::from_str(&stdout)?;
        let synced = info["synced_to_chain"].as_bool().unwrap_or(false);

        Ok(synced)
    }

    /// Create a bolt11 invoice on LND.
    ///
    /// Returns the `payment_request` (bolt11 string) from the response.
    pub async fn add_invoice(&self, amount_msats: u64, memo: &str) -> anyhow::Result<String> {
        // lncli addinvoice --amt_msat <msats> --memo <memo>
        let amount_str = amount_msats.to_string();
        let output = self
            .run_lncli(&["addinvoice", "--amt_msat", &amount_str, "--memo", memo])
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            anyhow::bail!("lncli addinvoice failed: {} {}", stderr, stdout);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let result: serde_json::Value =
            serde_json::from_str(&stdout).context("Failed to parse addinvoice response")?;
        let bolt11 = result["payment_request"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("payment_request not found in response: {}", stdout))?
            .to_string();

        Ok(bolt11)
    }

    /// Wait for LND to sync to chain.
    pub async fn wait_synced(&self, timeout: Duration) -> anyhow::Result<()> {
        let start = std::time::Instant::now();
        let poll_interval = Duration::from_millis(500);

        while start.elapsed() < timeout {
            if self.is_synced().await? {
                info!("LND synced to chain");
                return Ok(());
            }
            tokio::time::sleep(poll_interval).await;
        }

        anyhow::bail!("LND did not sync within {:?}", timeout)
    }

    /// Connect LND to a Lightning peer.
    pub async fn connect_peer(&self, pubkey: &str, host_port: &str) -> anyhow::Result<()> {
        let peer_addr = format!("{}@{}", pubkey, host_port);
        let output = self.run_lncli(&["connect", &peer_addr]).await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            // "already connected" is not an error
            if !stderr.contains("already connected") {
                anyhow::bail!("lncli connect failed: {}", stderr);
            }
        }
        info!("LND connected to peer: {}", peer_addr);
        Ok(())
    }

    /// Open a channel from LND to a peer.
    ///
    /// `push_sats` is the amount (in sats) to push to the remote side immediately,
    /// giving the remote outbound liquidity without needing them to fund.
    pub async fn open_channel(
        &self,
        pubkey: &str,
        capacity_sats: u64,
        push_sats: Option<u64>,
    ) -> anyhow::Result<()> {
        let cap_str = capacity_sats.to_string();
        let push_str = push_sats.map(|p| p.to_string());

        // --private: open unannounced channel so LDK (which has no announcement addresses
        // configured) does not reject it with "Channel request rejected" (ldk-node rejects
        // inbound announced channels when may_announce_channel() fails).
        let mut args = vec![
            "openchannel",
            "--node_key",
            pubkey,
            "--local_amt",
            &cap_str,
            "--private",
        ];
        if let Some(ref push) = push_str {
            args.extend_from_slice(&["--push_amt", push]);
        }

        let output = self.run_lncli(&args).await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            anyhow::bail!("lncli openchannel failed: {} {}", stderr, stdout);
        }

        info!(
            "LND opened channel to {} ({} sats, push={:?} sats)",
            pubkey, capacity_sats, push_sats
        );
        Ok(())
    }

    /// Wait for LND's Funding Manager (FNDG) to be ready to accept channel operations.
    ///
    /// `getinfo` succeeds early in LND startup but FNDG initializes later.
    /// Polling `walletbalance` confirms the wallet subsystem is fully ready,
    /// avoiding "funding failed due to internal error" when opening channels.
    pub async fn wait_funding_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        let start = std::time::Instant::now();
        let poll_interval = Duration::from_millis(500);

        while start.elapsed() < timeout {
            let output = self.run_lncli(&["walletbalance"]).await;
            if let Ok(output) = output {
                if output.status.success() {
                    info!("LND wallet/funding manager is ready");
                    return Ok(());
                }
            }
            tokio::time::sleep(poll_interval).await;
        }

        anyhow::bail!("LND funding manager did not become ready within {:?}", timeout)
    }
}
