//! Process manager for orchestrating multiple services.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use tracing::{error, info, warn};

use super::ProcessHandle;

/// Default grace period for SIGTERM before SIGKILL (2 seconds).
pub const DEFAULT_GRACE_PERIOD: Duration = Duration::from_secs(2);

/// Default timeout for SIGKILL (5 seconds).
pub const DEFAULT_KILL_TIMEOUT: Duration = Duration::from_secs(5);

/// Manages multiple processes with ordered startup and shutdown.
#[derive(Debug, Default)]
pub struct ProcessManager {
    /// Running processes keyed by name
    processes: HashMap<String, ProcessHandle>,
    /// Order in which processes were started (for reverse shutdown)
    startup_order: Vec<String>,
    /// Base directory for logs
    logs_dir: PathBuf,
}

impl ProcessManager {
    /// Creates a new process manager.
    pub fn new(logs_dir: PathBuf) -> Self {
        Self {
            processes: HashMap::new(),
            startup_order: Vec::new(),
            logs_dir,
        }
    }

    /// Returns the logs directory.
    pub fn logs_dir(&self) -> &PathBuf {
        &self.logs_dir
    }

    /// Spawns a new process and registers it.
    pub async fn spawn(
        &mut self,
        name: impl Into<String>,
        cmd: impl AsRef<str>,
        args: &[&str],
        env: &[(&str, &str)],
        work_dir: Option<&PathBuf>,
    ) -> anyhow::Result<()> {
        let name = name.into();
        let log_file = self.logs_dir.join(format!("{}.log", name));

        // Ensure logs directory exists
        tokio::fs::create_dir_all(&self.logs_dir).await?;

        let handle = ProcessHandle::spawn(&name, cmd, args, env, work_dir, log_file).await?;

        self.processes.insert(name.clone(), handle);
        self.startup_order.push(name);

        Ok(())
    }

    /// Gets a reference to a process by name.
    pub fn get(&self, name: &str) -> Option<&ProcessHandle> {
        self.processes.get(name)
    }

    /// Gets a mutable reference to a process by name.
    pub fn get_mut(&mut self, name: &str) -> Option<&mut ProcessHandle> {
        self.processes.get_mut(name)
    }

    /// Returns all process names in startup order.
    pub fn names(&self) -> &[String] {
        &self.startup_order
    }

    /// Checks if a process is running.
    pub fn is_running(&mut self, name: &str) -> bool {
        self.processes
            .get_mut(name)
            .map(|p| p.is_running())
            .unwrap_or(false)
    }

    /// Returns the number of running processes.
    pub fn running_count(&mut self) -> usize {
        let mut count = 0;
        for handle in self.processes.values_mut() {
            if handle.is_running() {
                count += 1;
            }
        }
        count
    }

    /// Stops a specific process.
    pub async fn stop(&mut self, name: &str) -> anyhow::Result<()> {
        if let Some(handle) = self.processes.get_mut(name) {
            handle
                .stop(DEFAULT_GRACE_PERIOD, DEFAULT_KILL_TIMEOUT)
                .await?;
        }
        Ok(())
    }

    /// Stops all processes in reverse startup order.
    pub async fn stop_all(&mut self) -> anyhow::Result<()> {
        info!("Stopping all processes...");

        // Stop in reverse order
        let names: Vec<String> = self.startup_order.iter().rev().cloned().collect();

        for name in names {
            if let Some(handle) = self.processes.get_mut(&name) {
                if handle.is_running() {
                    info!("Stopping '{}'...", name);
                    if let Err(e) = handle
                        .stop(DEFAULT_GRACE_PERIOD, DEFAULT_KILL_TIMEOUT)
                        .await
                    {
                        error!("Error stopping '{}': {}", name, e);
                    }
                }
            }
        }

        info!("All processes stopped");
        Ok(())
    }

    /// Returns the log file path for a process.
    pub fn log_file(&self, name: &str) -> Option<PathBuf> {
        self.processes.get(name).map(|p| p.log_file().clone())
    }

    /// Returns all log file paths.
    pub fn all_log_files(&self) -> Vec<(String, PathBuf)> {
        self.processes
            .iter()
            .map(|(name, handle)| (name.clone(), handle.log_file().clone()))
            .collect()
    }

    /// Returns a map of running process name → PID for all currently running processes.
    pub fn running_pids(&self) -> std::collections::HashMap<String, u32> {
        self.startup_order
            .iter()
            .filter_map(|name| {
                self.processes
                    .get(name)
                    .and_then(|h| h.pid())
                    .map(|pid| (name.clone(), pid))
            })
            .collect()
    }

    /// Waits for all processes to exit.
    pub async fn wait_all(&mut self) -> anyhow::Result<()> {
        for name in &self.startup_order {
            if let Some(handle) = self.processes.get_mut(name) {
                match handle.wait().await {
                    Ok(status) => info!("Process '{}' exited: {}", name, status),
                    Err(e) => warn!("Error waiting for '{}': {}", name, e),
                }
            }
        }
        Ok(())
    }
}

impl Drop for ProcessManager {
    fn drop(&mut self) {
        // Processes will be killed by their own Drop impl
        if !self.processes.is_empty() {
            let mut running = Vec::new();
            for (name, handle) in self.processes.iter_mut() {
                if handle.is_running() {
                    running.push(name.clone());
                }
            }

            if !running.is_empty() {
                warn!(
                    "ProcessManager dropped with running processes: {:?}",
                    running
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_manager_spawn_and_stop() {
        let tmp = tempdir().unwrap();
        let mut manager = ProcessManager::new(tmp.path().to_path_buf());

        manager
            .spawn("test1", "sleep", &["10"], &[], None)
            .await
            .unwrap();

        manager
            .spawn("test2", "sleep", &["10"], &[], None)
            .await
            .unwrap();

        assert_eq!(manager.running_count(), 2);
        assert_eq!(manager.names(), &["test1", "test2"]);

        manager.stop_all().await.unwrap();

        assert_eq!(manager.running_count(), 0);
    }
}
