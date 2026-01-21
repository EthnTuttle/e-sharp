//! Service definitions for the development environment.
//!
//! Each service module provides functions to start and configure
//! a specific component of the ehash stack.

pub mod bitcoind;
pub mod ehash_mint;
pub mod jdc;
pub mod jds;
pub mod mujina;
pub mod pool;
// Note: template_provider module kept for reference but not used
// Pool and JDC now connect directly to bitcoin-node via IPC socket
// pub mod template_provider;
pub mod translator;

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;

use crate::process::ProcessManager;

/// Trait for services that can be started in the dev environment.
#[async_trait]
pub trait Service: Send + Sync {
    /// Returns the service name.
    fn name(&self) -> &str;

    /// Starts the service.
    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()>;

    /// Checks if the service is ready to accept connections.
    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()>;

    /// Returns the port this service listens on (if applicable).
    fn port(&self) -> Option<u16> {
        None
    }
}

/// Helper to find a binary in PATH or a specific location.
pub fn find_binary(name: &str, config_path: &str) -> String {
    if config_path.contains('/') || config_path.contains('\\') {
        // Absolute or relative path specified in config
        config_path.to_string()
    } else {
        // Try to find in PATH, fall back to config value
        which::which(name)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| config_path.to_string())
    }
}

/// Helper to create a config file in a temporary location.
pub async fn write_config_file(
    data_dir: &PathBuf,
    service_name: &str,
    content: &str,
) -> anyhow::Result<PathBuf> {
    let config_dir = data_dir.join("config");
    tokio::fs::create_dir_all(&config_dir).await?;

    let config_path = config_dir.join(format!("{}.toml", service_name));
    tokio::fs::write(&config_path, content).await?;

    Ok(config_path)
}
