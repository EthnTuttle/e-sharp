//! SSH remote transport — executes daemon commands on a remote host via OpenSSH.
//!
//! All code is gated behind `#[cfg(feature = "ssh")]` and uses the `openssh` crate
//! with ControlMaster multiplexing for efficient connection reuse.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use openssh::{KnownHosts, Session, SessionBuilder};
use tracing::{debug, info, warn};

use super::DaemonController;
use crate::types::ServiceId;

/// SSH-based executor that runs daemon commands on a remote host.
pub struct SshExecutor {
    session: Option<Session>,
    host: String,
    user: String,
    port: u16,
}

impl SshExecutor {
    /// Create a new SshExecutor (not yet connected).
    pub fn new(host: String, user: String, port: u16) -> Self {
        Self {
            session: None,
            host,
            user,
            port,
        }
    }

    /// Establish the SSH session using ControlMaster multiplexing.
    pub async fn connect(&mut self) -> Result<()> {
        info!(
            "Connecting to {}@{}:{}",
            self.user, self.host, self.port
        );

        let session = SessionBuilder::default()
            .user(self.user.clone())
            .port(self.port)
            .known_hosts_check(KnownHosts::Accept)
            .control_directory(std::env::temp_dir())
            .connect(&self.host)
            .await
            .with_context(|| {
                format!(
                    "Failed to connect to {}@{}:{}",
                    self.user, self.host, self.port
                )
            })?;

        info!("SSH session established to {}@{}", self.user, self.host);
        self.session = Some(session);
        Ok(())
    }

    /// Disconnect the SSH session gracefully.
    pub async fn disconnect(&mut self) -> Result<()> {
        if let Some(session) = self.session.take() {
            session.close().await.context("Failed to close SSH session")?;
            info!("SSH session closed for {}@{}", self.user, self.host);
        }
        Ok(())
    }

    /// Returns true if a session is currently held.
    pub fn is_connected(&self) -> bool {
        self.session.is_some()
    }

    /// Get a reference to the active session, or error if disconnected.
    fn session(&self) -> Result<&Session> {
        self.session
            .as_ref()
            .ok_or_else(|| anyhow!("SSH session not connected to {}@{}", self.user, self.host))
    }

    /// Run a remote command and return its stdout as a String.
    async fn run_command(&self, command: &str) -> Result<String> {
        let session = self.session()?;
        let output = session
            .command("sh")
            .arg("-c")
            .arg(command)
            .output()
            .await
            .with_context(|| format!("Failed to execute remote command: {}", command))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            debug!(
                "Remote command failed ({}): {} — stderr: {}",
                output.status, command, stderr
            );
        }

        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    /// Run a remote command and return whether it succeeded (exit 0).
    async fn run_command_ok(&self, command: &str) -> Result<bool> {
        let session = self.session()?;
        let output = session
            .command("sh")
            .arg("-c")
            .arg(command)
            .output()
            .await
            .with_context(|| format!("Failed to execute remote command: {}", command))?;

        Ok(output.status.success())
    }
}

#[async_trait]
impl DaemonController for SshExecutor {
    async fn start_service(
        &self,
        service: ServiceId,
        cmd: &str,
        args: &[String],
        env: &HashMap<String, String>,
        log_file: PathBuf,
    ) -> Result<u32> {
        let session = self.session()?;

        // Build the environment prefix
        let env_prefix: String = env
            .iter()
            .map(|(k, v)| format!("{}={}", k, shell_escape(v)))
            .collect::<Vec<_>>()
            .join(" ");

        // Build the full command with args
        let args_str: String = args.iter().map(|a| shell_escape(a)).collect::<Vec<_>>().join(" ");

        let log_path = log_file.display();

        // nohup + redirect stdout/stderr to log, background, print PID
        let remote_cmd = format!(
            "{env_prefix} nohup {cmd} {args_str} > {log_path} 2>&1 & echo $!"
        );

        info!(
            "Starting {} on remote: {}",
            service.display_name(),
            remote_cmd
        );

        let output = session
            .command("sh")
            .arg("-c")
            .arg(&remote_cmd)
            .output()
            .await
            .with_context(|| format!("Failed to start {} remotely", service.display_name()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!(
                "Failed to start {} on remote: {}",
                service.display_name(),
                stderr
            ));
        }

        let pid_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let pid: u32 = pid_str.parse().with_context(|| {
            format!(
                "Failed to parse PID from remote start of {}: {:?}",
                service.display_name(),
                pid_str
            )
        })?;

        info!(
            "{} started on remote with PID {}",
            service.display_name(),
            pid
        );
        Ok(pid)
    }

    async fn stop_service(&self, pid: u32, grace_period: Duration) -> Result<()> {
        info!("Sending SIGTERM to remote PID {}", pid);

        let term_ok = self
            .run_command_ok(&format!("kill -TERM {}", pid))
            .await?;

        if !term_ok {
            warn!("kill -TERM {} failed (process may already be dead)", pid);
            return Ok(());
        }

        // Wait for the grace period then check if still alive
        tokio::time::sleep(grace_period).await;

        let still_alive = self
            .run_command_ok(&format!("kill -0 {}", pid))
            .await
            .unwrap_or(false);

        if still_alive {
            warn!("Remote PID {} still alive after grace period, sending SIGKILL", pid);
            let _ = self.run_command_ok(&format!("kill -KILL {}", pid)).await;
        }

        Ok(())
    }

    async fn is_alive(&self, pid: u32) -> Result<bool> {
        self.run_command_ok(&format!("kill -0 {}", pid)).await
    }

    async fn health_check(&self, host: &str, port: u16) -> Result<bool> {
        // Use a remote TCP check via bash built-in or nc
        let cmd = format!(
            "timeout 2 bash -c 'echo > /dev/tcp/{}/{}'",
            host, port
        );
        self.run_command_ok(&cmd).await
    }
}

/// Minimal shell escaping for arguments passed to remote sh -c.
fn shell_escape(s: &str) -> String {
    if s.is_empty() {
        return "''".to_string();
    }
    // If the string contains no special chars, return as-is
    if s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '/' || c == '.') {
        return s.to_string();
    }
    // Otherwise wrap in single quotes, escaping existing single quotes
    format!("'{}'", s.replace('\'', "'\\''"))
}

impl Drop for SshExecutor {
    fn drop(&mut self) {
        if self.session.is_some() {
            warn!(
                "SshExecutor for {}@{} dropped without explicit disconnect",
                self.user, self.host
            );
            // Session will be dropped, which triggers cleanup in openssh
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shell_escape_simple() {
        assert_eq!(shell_escape("hello"), "hello");
        assert_eq!(shell_escape("/usr/bin/foo"), "/usr/bin/foo");
        assert_eq!(shell_escape("foo-bar_baz.txt"), "foo-bar_baz.txt");
    }

    #[test]
    fn test_shell_escape_special() {
        assert_eq!(shell_escape("hello world"), "'hello world'");
        assert_eq!(shell_escape("it's"), "'it'\\''s'");
        assert_eq!(shell_escape(""), "''");
    }
}
