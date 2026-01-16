//! Template Provider service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{find_binary, write_config_file, Service};
use crate::config::{BitcoindConfig, TemplateProviderConfig};
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;

/// Template Provider service using sv2-tp.
/// 
/// Note: sv2-tp requires Bitcoin Core v30+ with IPC support (bitcoin-node binary).
/// It connects to Bitcoin Core via Unix socket, not RPC.
pub struct TemplateProviderService {
    config: TemplateProviderConfig,
    bitcoind_config: BitcoindConfig,
    data_dir: PathBuf,
}

impl TemplateProviderService {
    /// Creates a new template provider service.
    pub fn new(
        config: TemplateProviderConfig,
        bitcoind_config: BitcoindConfig,
        data_dir: PathBuf,
    ) -> Self {
        Self {
            config,
            bitcoind_config,
            data_dir,
        }
    }

    /// Returns the Bitcoin Core data directory for IPC socket path.
    fn bitcoind_datadir(&self) -> PathBuf {
        self.data_dir.parent().unwrap_or(&self.data_dir).join("bitcoind")
    }
}

#[async_trait]
impl Service for TemplateProviderService {
    fn name(&self) -> &str {
        "template-provider"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("template-provider", &self.config.bin);
        let bitcoind_datadir = self.bitcoind_datadir();
        
        // sv2-tp uses command-line args, not a config file
        // It connects to Bitcoin Core via IPC (Unix socket)
        let datadir_arg = format!("-datadir={}", bitcoind_datadir.display());
        let port_arg = format!("-sv2port={}", self.config.port);
        
        let args: &[&str] = &[
            "-regtest",
            &datadir_arg,
            &port_arg,
            "-sv2interval=5",
            "-sv2feedelta=0",
            "-debug=sv2",
            "-printtoconsole",
        ];

        manager
            .spawn(
                self.name(),
                &bin,
                args,
                &[],
                None,
            )
            .await?;

        info!("Template Provider started on port {}", self.config.port);
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        poll_tcp_port(self.name(), "127.0.0.1", self.config.port, timeout).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.port)
    }
}
