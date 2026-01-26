//! ehash-mint service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{find_binary, write_config_file, Service};
use crate::config::EhashMintConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;
use crate::test_keys::{test_authority_public_key_hex, test_authority_secret_key_hex};

/// ehash-mint service.
pub struct EhashMintService {
    config: EhashMintConfig,
    data_dir: PathBuf,
}

impl EhashMintService {
    /// Creates a new ehash-mint service.
    pub fn new(config: EhashMintConfig, data_dir: PathBuf) -> Self {
        Self { config, data_dir }
    }

    async fn write_mint_config(&self) -> anyhow::Result<PathBuf> {
        let db_path = self.data_dir.join("ehash-mint.db");

        let config_content = format!(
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
base_reward = 1000000
block_bonus_multiplier = 100
quote_expiry_secs = 86400

[database]
type = "sqlite"
path = "{db_path}"

[logging]
level = "debug"
format = "text"
"#,
            sv2_port = self.config.sv2_port,
            http_port = self.config.http_port,
            pub_key = test_authority_public_key_hex(),
            sec_key = test_authority_secret_key_hex(),
            db_path = db_path.display(),
        );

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

        info!(
            "ehash-mint started (sv2={}, http={})",
            self.config.sv2_port, self.config.http_port
        );
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        // Wait for the Sv2 listener to be ready (HTTP API not yet implemented)
        poll_tcp_port(self.name(), "127.0.0.1", self.config.sv2_port, timeout).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.http_port)
    }
}
