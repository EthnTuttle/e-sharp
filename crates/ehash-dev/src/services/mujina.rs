//! Mujina miner service (CPU mining for testing).

use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{Service, find_binary};
use crate::config::MujinaConfig;
use crate::process::ProcessManager;

/// Mujina miner service for CPU mining in the dev environment.
pub struct MujinaService {
    config: MujinaConfig,
    translator_port: u16,
    /// The miner's hpub (from the dev wallet).
    hpub: String,
}

impl MujinaService {
    /// Creates a new mujina service.
    pub fn new(config: MujinaConfig, translator_port: u16, hpub: String) -> Self {
        Self {
            config,
            translator_port,
            hpub,
        }
    }
}

#[async_trait]
impl Service for MujinaService {
    fn name(&self) -> &str {
        "mujina"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("mujina-minerd", &self.config.bin);

        // Build environment variable values
        let pool_url = format!("stratum+tcp://127.0.0.1:{}", self.translator_port);
        let pool_user = format!("{}.mujina", self.hpub);
        let threads = self.config.threads.to_string();
        let forced_rate = self.config.forced_rate.to_string();

        // Environment variables for CPU mining mode
        let env: &[(&str, &str)] = &[
            ("MUJINA_POOL_URL", &pool_url),
            ("MUJINA_POOL_USER", &pool_user),
            ("MUJINA_POOL_PASS", "x"),
            ("MUJINA_CPUMINER_THREADS", &threads),
            ("MUJINA_POOL_FORCED_RATE", &forced_rate),
            ("RUST_LOG", "mujina_miner=info"),
        ];

        manager.spawn(self.name(), &bin, &[], env, None).await?;

        info!(
            "mujina started (CPU mining, {} threads, target {} shares/min, user={})",
            self.config.threads, self.config.forced_rate, pool_user
        );
        Ok(())
    }

    async fn wait_ready(&self, _timeout: Duration) -> anyhow::Result<()> {
        // Mujina connects outbound to translator, no port to poll
        // Give it a moment to start up
        tokio::time::sleep(Duration::from_secs(2)).await;
        Ok(())
    }

    fn port(&self) -> Option<u16> {
        // Mujina doesn't listen on a port
        None
    }
}
