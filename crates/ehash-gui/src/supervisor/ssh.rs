//! SSH-based remote systemd supervisor.
//!
//! Provides the same operations as the local `systemd` module but executes
//! them on a remote host via an `openssh::Session`.

use anyhow::{Context, Result};
use openssh::{Session, Stdio};
use tokio::io::AsyncRead;
use tracing::{debug, info, warn};

/// Start a systemd user service on the remote host.
pub async fn ssh_start_unit(session: &Session, unit: &str) -> Result<()> {
    debug!("SSH: systemctl --user start {}", unit);

    let output = session
        .command("systemctl")
        .args(["--user", "start", unit])
        .output()
        .await
        .with_context(|| format!("SSH: failed to run systemctl --user start {}", unit))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("SSH: systemctl --user start {} failed: {}", unit, stderr);
    }

    info!("SSH: started systemd unit: {}", unit);
    Ok(())
}

/// Stop a systemd user service on the remote host.
pub async fn ssh_stop_unit(session: &Session, unit: &str) -> Result<()> {
    debug!("SSH: systemctl --user stop {}", unit);

    let output = session
        .command("systemctl")
        .args(["--user", "stop", unit])
        .output()
        .await
        .with_context(|| format!("SSH: failed to run systemctl --user stop {}", unit))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("SSH: systemctl --user stop {} failed: {}", unit, stderr);
    }

    info!("SSH: stopped systemd unit: {}", unit);
    Ok(())
}

/// Check if a systemd user service is active on the remote host.
pub async fn ssh_is_active(session: &Session, unit: &str) -> Result<bool> {
    debug!("SSH: systemctl --user is-active {}", unit);

    let output = session
        .command("systemctl")
        .args(["--user", "is-active", unit])
        .output()
        .await
        .with_context(|| format!("SSH: failed to run systemctl --user is-active {}", unit))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout.trim() == "active")
}

/// Get the main PID of a systemd user service on the remote host.
/// Returns `None` if the service is not running or the PID cannot be determined.
pub async fn ssh_get_pid(session: &Session, unit: &str) -> Result<Option<u32>> {
    debug!("SSH: systemctl --user show --property=MainPID {}", unit);

    let output = session
        .command("systemctl")
        .args(["--user", "show", "--property=MainPID", unit])
        .output()
        .await
        .with_context(|| {
            format!(
                "SSH: failed to run systemctl --user show --property=MainPID {}",
                unit
            )
        })?;

    if !output.status.success() {
        return Ok(None);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let pid = stdout
        .trim()
        .strip_prefix("MainPID=")
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&pid| pid != 0);

    Ok(pid)
}

/// Stream journal logs for a systemd user service on the remote host.
///
/// Returns an `AsyncRead` handle attached to the stdout of a remote
/// `journalctl --user -f -u <unit>` process. The caller can read lines
/// from this stream to get real-time log output.
pub async fn ssh_stream_logs(
    session: &Session,
    unit: &str,
) -> Result<impl AsyncRead + Unpin> {
    debug!("SSH: journalctl --user -f -u {}", unit);

    let mut child = session
        .command("journalctl")
        .args(["--user", "-f", "--no-pager", "-o", "short-iso", "-u", unit])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .await
        .with_context(|| format!("SSH: failed to spawn journalctl for {}", unit))?;

    let stdout = child
        .stdout()
        .take()
        .context("SSH: failed to capture journalctl stdout")?;

    Ok(stdout)
}

/// Get the ActiveState property of a remote systemd user service.
pub async fn ssh_active_state(session: &Session, unit: &str) -> Option<String> {
    debug!("SSH: systemctl --user show --property=ActiveState {}", unit);

    let output = session
        .command("systemctl")
        .args(["--user", "show", "--property=ActiveState", unit])
        .output()
        .await;

    match output {
        Ok(o) if o.status.success() => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            stdout
                .trim()
                .strip_prefix("ActiveState=")
                .map(|s| s.to_string())
        }
        Ok(_) => None,
        Err(e) => {
            warn!("SSH: failed to get ActiveState for {}: {}", unit, e);
            None
        }
    }
}

/// Connect to a remote host, returning an `openssh::Session`.
///
/// Uses the system SSH agent and default key discovery. The destination
/// should be in the form `user@host` or just `host` (uses current user).
pub async fn connect(destination: &str) -> Result<Session> {
    info!("Opening SSH session to {}", destination);
    let session = Session::connect_mux(destination, openssh::KnownHosts::Accept)
        .await
        .with_context(|| format!("failed to open SSH session to {}", destination))?;
    Ok(session)
}
