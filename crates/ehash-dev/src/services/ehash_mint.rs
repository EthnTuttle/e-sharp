//! ehash-mint service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{find_binary, write_config_file, Service};
use crate::config::{BitcoindConfig, EhashMintConfig};
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;
use crate::test_keys::{
    test_authority_public_key_hex, test_authority_secret_key_hex, TEST_IROH_PAIR_TOKEN_SECRET,
};

/// ehash-mint service.
pub struct EhashMintService {
    config: EhashMintConfig,
    bitcoind_config: BitcoindConfig,
    data_dir: PathBuf,
    /// Whether LDK is enabled for Lightning payments.
    ldk_enabled: bool,
}

impl EhashMintService {
    /// Creates a new ehash-mint service.
    pub fn new(
        config: EhashMintConfig,
        bitcoind_config: BitcoindConfig,
        data_dir: PathBuf,
    ) -> Self {
        Self {
            config,
            bitcoind_config,
            data_dir,
            ldk_enabled: false,
        }
    }

    /// Enable LDK for Lightning payments.
    pub fn with_ldk(mut self, enabled: bool) -> Self {
        self.ldk_enabled = enabled;
        self
    }

    async fn write_mint_config(&self) -> anyhow::Result<PathBuf> {
        let db_path = self.data_dir.join("ehash-mint.db");
        let ldk_storage_dir = self.data_dir.join("ldk-data");

        let mut config_content = format!(
            r#"# ehash-mint configuration for ehash-dev

[sv2]
listen_host = "0.0.0.0"
listen_port = {sv2_port}
authority_public_key = "{pub_key}"
authority_secret_key = "{sec_key}"

[mint]
listen_host = "127.0.0.1"
listen_port = {http_port}
name = "ehash-dev Mint"
description = "Development mint for ehash testing"
base_reward = 1000
block_bonus_multiplier = 100
quote_expiry_secs = 86400

[database]
type = "sqlite"
path = "{db_path}"

[bitcoin_rpc]
host = "127.0.0.1"
port = {btc_rpc_port}
user = "{btc_rpc_user}"
password = "{btc_rpc_pass}"

[iroh]
pair_token_secret = "{pair_token_secret}"

[logging]
level = "debug"
format = "text"
"#,
            sv2_port = self.config.sv2_port,
            http_port = self.config.http_port,
            pub_key = test_authority_public_key_hex(),
            sec_key = test_authority_secret_key_hex(),
            db_path = db_path.display(),
            btc_rpc_port = self.bitcoind_config.rpc_port,
            btc_rpc_user = self.bitcoind_config.rpc_user,
            btc_rpc_pass = self.bitcoind_config.rpc_password,
            pair_token_secret = TEST_IROH_PAIR_TOKEN_SECRET,
        );

        // Add keyset lifecycle overrides if configured (used in tests to shorten expiry/maturity)
        if self.config.melting_expiry_blocks.is_some()
            || self.config.state_check_interval_secs.is_some()
            || self.config.coinbase_maturity_blocks.is_some()
            || self.config.retarget_detection_enabled.is_some()
            || self.config.retarget_require_epoch_boundary.is_some()
            || self.config.retarget_poll_interval_secs.is_some()
        {
            let mut keyset_section = "\n[keyset]\n".to_string();
            if let Some(b) = self.config.melting_expiry_blocks {
                keyset_section.push_str(&format!("melting_expiry_blocks = {}\n", b));
            }
            if let Some(i) = self.config.state_check_interval_secs {
                keyset_section.push_str(&format!("state_check_interval_secs = {}\n", i));
            }
            if let Some(m) = self.config.coinbase_maturity_blocks {
                keyset_section.push_str(&format!("coinbase_maturity_blocks = {}\n", m));
            }
            if let Some(e) = self.config.retarget_detection_enabled {
                keyset_section.push_str(&format!("retarget_detection_enabled = {}\n", e));
            }
            if let Some(b) = self.config.retarget_require_epoch_boundary {
                keyset_section.push_str(&format!("retarget_require_epoch_boundary = {}\n", b));
            }
            if let Some(p) = self.config.retarget_poll_interval_secs {
                keyset_section.push_str(&format!("retarget_poll_interval_secs = {}\n", p));
            }
            config_content.push_str(&keyset_section);
        }

        // Add LDK config if enabled
        if self.ldk_enabled {
            config_content.push_str(&format!(
                r#"
[ldk]
enabled = true
storage_dir = "{ldk_storage_dir}"
listen_host = "127.0.0.1"
listen_port = {ldk_p2p_port}
web_port = {ldk_web_port}
network = "regtest"
fee_percent = 0.01
min_fee = 10
"#,
                ldk_storage_dir = ldk_storage_dir.display(),
                ldk_p2p_port = self.config.ldk_p2p_port,
                ldk_web_port = self.config.ldk_web_port,
            ));
        }

        write_config_file(&self.data_dir, "ehash-mint", &config_content).await
    }
}

#[async_trait]
impl Service for EhashMintService {
    fn name(&self) -> &str {
        "ehash-mint"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("ehash-mint", &self.config.bin);
        let config_path = self.write_mint_config().await?;
        let config_path_str = config_path.to_string_lossy().to_string();

        let env = &[("RUST_LOG", "debug,h2=warn,hyper=warn,tower=warn")];
        manager
            .spawn(self.name(), &bin, &["-c", &config_path_str], env, None)
            .await?;

        if self.ldk_enabled {
            info!(
                "ehash-mint started (sv2={}, http={}, ldk_p2p={}, ldk_web={})",
                self.config.sv2_port,
                self.config.http_port,
                self.config.ldk_p2p_port,
                self.config.ldk_web_port
            );
        } else {
            info!(
                "ehash-mint started (sv2={}, http={})",
                self.config.sv2_port, self.config.http_port
            );
        }
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        // Wait for the Sv2 listener to be ready
        poll_tcp_port(self.name(), "127.0.0.1", self.config.sv2_port, timeout).await?;

        // Wait for HTTP API
        poll_tcp_port(self.name(), "127.0.0.1", self.config.http_port, timeout).await?;

        // If LDK is enabled, wait for both P2P and web ports
        if self.ldk_enabled {
            poll_tcp_port(
                &format!("{}-ldk-p2p", self.name()),
                "127.0.0.1",
                self.config.ldk_p2p_port,
                timeout,
            )
            .await?;
            poll_tcp_port(
                &format!("{}-ldk-web", self.name()),
                "127.0.0.1",
                self.config.ldk_web_port,
                timeout,
            )
            .await?;
        }

        Ok(())
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.http_port)
    }
}
