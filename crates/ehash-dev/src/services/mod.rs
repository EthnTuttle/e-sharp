//! Service definitions for the development environment.
//!
//! Each service module provides functions to start and configure
//! a specific component of the ehash stack.

pub mod bitcoind;
pub mod ehash_mint;
pub mod jdc;
pub mod jds;
pub mod lnd;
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
///
/// Search order:
/// 1. If config_path contains a path separator, use it directly
/// 2. Check forks/sv2-apps/miner-apps/target/release/{name} (fork release build)
/// 3. Check target/release/{name} (workspace release build)
/// 4. Check forks/sv2-apps/miner-apps/target/debug/{name} (fork debug build)
/// 5. Check target/debug/{name} (workspace debug build)
/// 6. Search PATH via which::which
/// 7. Fall back to config_path
pub fn find_binary(name: &str, config_path: &str) -> String {
    if config_path.contains('/') || config_path.contains('\\') {
        // Absolute or relative path specified in config
        return config_path.to_string();
    }

    // Check for local builds in target directory
    // This prioritizes locally-built binaries over system PATH
    let workspace_root = std::env::current_dir().unwrap_or_default();

    // Search paths in priority order (release builds preferred)
    let search_paths = [
        // Fork builds (for translator, jdc which are in sv2-apps)
        workspace_root.join("forks/sv2-apps/miner-apps/target/release").join(name),
        // Mujina fork builds
        workspace_root.join("forks/mujina/target/release").join(name),
        // Workspace builds
        workspace_root.join("target/release").join(name),
        // Fork debug builds
        workspace_root.join("forks/sv2-apps/miner-apps/target/debug").join(name),
        // Mujina fork debug builds
        workspace_root.join("forks/mujina/target/debug").join(name),
        // Workspace debug builds
        workspace_root.join("target/debug").join(name),
    ];

    tracing::debug!("find_binary: looking for '{}', cwd={}", name, workspace_root.display());
    for path in &search_paths {
        let exists = path.exists();
        tracing::debug!("  checking: {} (exists={})", path.display(), exists);
        if exists {
            tracing::info!("Using local binary for '{}': {}", name, path.display());
            return path.to_string_lossy().to_string();
        }
    }

    // Try to find in PATH, fall back to config value
    which::which(name)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| config_path.to_string())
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
