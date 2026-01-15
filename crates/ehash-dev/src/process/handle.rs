//! Process handle for managing a single child process.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use nix::sys::signal::{self, Signal};
use nix::unistd::Pid;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio::time::timeout;
use tracing::{debug, error, info, warn};

/// A handle to a managed child process.
///
/// Provides graceful shutdown with SIGTERM followed by SIGKILL,
/// log capture, and readiness checking.
#[derive(Debug)]
pub struct ProcessHandle {
    /// Name of the process (for logging)
    name: String,
    /// The child process
    child: Option<Child>,
    /// Path to the log file
    log_file: PathBuf,
    /// Sender for log lines (for real-time monitoring)
    log_tx: Option<mpsc::Sender<String>>,
}

impl ProcessHandle {
    /// Spawns a new process.
    ///
    /// # Arguments
    ///
    /// * `name` - Name for logging
    /// * `cmd` - Command to run
    /// * `args` - Command arguments
    /// * `env` - Environment variables
    /// * `work_dir` - Working directory
    /// * `log_file` - Path to write stdout/stderr
    pub async fn spawn(
        name: impl Into<String>,
        cmd: impl AsRef<str>,
        args: &[&str],
        env: &[(&str, &str)],
        work_dir: Option<&PathBuf>,
        log_file: PathBuf,
    ) -> anyhow::Result<Self> {
        let name = name.into();
        info!("Spawning process '{}': {} {:?}", name, cmd.as_ref(), args);

        let mut command = Command::new(cmd.as_ref());
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        for (key, value) in env {
            command.env(key, value);
        }

        if let Some(dir) = work_dir {
            command.current_dir(dir);
        }

        let mut child = command.spawn()?;

        // Set up log capture
        let log_file_clone = log_file.clone();
        let name_clone = name.clone();

        // Spawn task to capture stdout
        if let Some(stdout) = child.stdout.take() {
            let log_path = log_file_clone.clone();
            let proc_name = name_clone.clone();
            tokio::spawn(async move {
                let reader = BufReader::new(stdout);
                let mut lines = reader.lines();
                let mut file = match tokio::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&log_path)
                    .await
                {
                    Ok(f) => f,
                    Err(e) => {
                        error!("[{}] Failed to open log file: {}", proc_name, e);
                        return;
                    }
                };

                while let Ok(Some(line)) = lines.next_line().await {
                    debug!("[{}] {}", proc_name, line);
                    use tokio::io::AsyncWriteExt;
                    let _ = file.write_all(format!("{}\n", line).as_bytes()).await;
                }
            });
        }

        // Spawn task to capture stderr
        if let Some(stderr) = child.stderr.take() {
            let log_path = log_file_clone;
            let proc_name = name_clone;
            tokio::spawn(async move {
                let reader = BufReader::new(stderr);
                let mut lines = reader.lines();
                let mut file = match tokio::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&log_path)
                    .await
                {
                    Ok(f) => f,
                    Err(e) => {
                        error!("[{}] Failed to open log file for stderr: {}", proc_name, e);
                        return;
                    }
                };

                while let Ok(Some(line)) = lines.next_line().await {
                    debug!("[{}] stderr: {}", proc_name, line);
                    use tokio::io::AsyncWriteExt;
                    let _ = file.write_all(format!("[stderr] {}\n", line).as_bytes()).await;
                }
            });
        }

        info!("Process '{}' spawned with PID {:?}", name, child.id());

        Ok(Self {
            name,
            child: Some(child),
            log_file,
            log_tx: None,
        })
    }

    /// Returns the process name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the process ID if running.
    pub fn pid(&self) -> Option<u32> {
        self.child.as_ref().and_then(|c| c.id())
    }

    /// Returns the log file path.
    pub fn log_file(&self) -> &PathBuf {
        &self.log_file
    }

    /// Checks if the process is still running.
    pub fn is_running(&mut self) -> bool {
        if let Some(ref mut child) = self.child {
            match child.try_wait() {
                Ok(None) => true,  // Still running
                Ok(Some(status)) => {
                    info!("Process '{}' exited with status: {}", self.name, status);
                    false
                }
                Err(e) => {
                    error!("Error checking process '{}' status: {}", self.name, e);
                    false
                }
            }
        } else {
            false
        }
    }

    /// Gracefully stops the process.
    ///
    /// Sends SIGTERM and waits up to `grace_period` for exit.
    /// If still running, sends SIGKILL and waits up to `kill_timeout`.
    pub async fn stop(
        &mut self,
        grace_period: Duration,
        kill_timeout: Duration,
    ) -> anyhow::Result<()> {
        let Some(ref mut child) = self.child else {
            return Ok(());
        };

        let Some(pid) = child.id() else {
            return Ok(());
        };

        info!("Stopping process '{}' (PID {})", self.name, pid);

        // Send SIGTERM
        let nix_pid = Pid::from_raw(pid as i32);
        if let Err(e) = signal::kill(nix_pid, Signal::SIGTERM) {
            warn!("Failed to send SIGTERM to '{}': {}", self.name, e);
        }

        // Wait for graceful exit
        match timeout(grace_period, child.wait()).await {
            Ok(Ok(status)) => {
                info!("Process '{}' exited gracefully: {}", self.name, status);
                self.child = None;
                return Ok(());
            }
            Ok(Err(e)) => {
                warn!("Error waiting for '{}': {}", self.name, e);
            }
            Err(_) => {
                warn!(
                    "Process '{}' did not exit within {:?}, sending SIGKILL",
                    self.name, grace_period
                );
            }
        }

        // Send SIGKILL
        if let Err(e) = signal::kill(nix_pid, Signal::SIGKILL) {
            warn!("Failed to send SIGKILL to '{}': {}", self.name, e);
        }

        // Wait for forced exit
        match timeout(kill_timeout, child.wait()).await {
            Ok(Ok(status)) => {
                info!("Process '{}' killed: {}", self.name, status);
            }
            Ok(Err(e)) => {
                error!("Error waiting for '{}' after SIGKILL: {}", self.name, e);
            }
            Err(_) => {
                error!(
                    "Process '{}' did not exit after SIGKILL within {:?}",
                    self.name, kill_timeout
                );
            }
        }

        self.child = None;
        Ok(())
    }

    /// Waits for the process to exit.
    pub async fn wait(&mut self) -> anyhow::Result<std::process::ExitStatus> {
        if let Some(ref mut child) = self.child {
            let status = child.wait().await?;
            self.child = None;
            Ok(status)
        } else {
            anyhow::bail!("Process '{}' is not running", self.name)
        }
    }
}

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        if let Some(ref child) = self.child {
            if let Some(pid) = child.id() {
                warn!(
                    "ProcessHandle for '{}' dropped while still running (PID {}), sending SIGKILL",
                    self.name, pid
                );
                let nix_pid = Pid::from_raw(pid as i32);
                let _ = signal::kill(nix_pid, Signal::SIGKILL);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_spawn_and_stop() {
        let tmp = tempdir().unwrap();
        let log_file = tmp.path().join("test.log");

        let mut handle = ProcessHandle::spawn(
            "test-sleep",
            "sleep",
            &["10"],
            &[],
            None,
            log_file,
        )
        .await
        .unwrap();

        assert!(handle.is_running());
        assert!(handle.pid().is_some());

        handle
            .stop(Duration::from_secs(1), Duration::from_secs(1))
            .await
            .unwrap();

        assert!(!handle.is_running());
    }

    #[tokio::test]
    async fn test_spawn_short_lived() {
        let tmp = tempdir().unwrap();
        let log_file = tmp.path().join("test.log");

        let mut handle = ProcessHandle::spawn(
            "test-echo",
            "echo",
            &["hello"],
            &[],
            None,
            log_file.clone(),
        )
        .await
        .unwrap();

        // Wait for process to finish
        tokio::time::sleep(Duration::from_millis(100)).await;

        assert!(!handle.is_running());

        // Check log file was created
        assert!(log_file.exists());
    }
}
