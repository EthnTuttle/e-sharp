use anyhow::{Context, Result};
use tokio::process::Command;
use tracing::{debug, info, warn};

/// Run `systemctl --user daemon-reload`.
pub async fn daemon_reload() -> Result<()> {
    let output = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output()
        .await
        .context("failed to run systemctl --user daemon-reload")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("systemctl --user daemon-reload failed: {}", stderr);
    }

    info!("systemd user daemon reloaded");
    Ok(())
}

/// Start a systemd user service by unit name (e.g. "bitcoind.service").
pub async fn start(unit: &str) -> Result<()> {
    debug!("Running: systemctl --user start {}", unit);

    let output = Command::new("systemctl")
        .args(["--user", "start", unit])
        .output()
        .await
        .with_context(|| format!("failed to run systemctl --user start {}", unit))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("systemctl --user start {} failed: {}", unit, stderr);
    }

    info!("Started systemd unit: {}", unit);
    Ok(())
}

/// Stop a systemd user service by unit name.
pub async fn stop(unit: &str) -> Result<()> {
    debug!("Running: systemctl --user stop {}", unit);

    let output = Command::new("systemctl")
        .args(["--user", "stop", unit])
        .output()
        .await
        .with_context(|| format!("failed to run systemctl --user stop {}", unit))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("systemctl --user stop {} failed: {}", unit, stderr);
    }

    info!("Stopped systemd unit: {}", unit);
    Ok(())
}

/// Restart a systemd user service by unit name.
pub async fn restart(unit: &str) -> Result<()> {
    debug!("Running: systemctl --user restart {}", unit);

    let output = Command::new("systemctl")
        .args(["--user", "restart", unit])
        .output()
        .await
        .with_context(|| format!("failed to run systemctl --user restart {}", unit))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("systemctl --user restart {} failed: {}", unit, stderr);
    }

    info!("Restarted systemd unit: {}", unit);
    Ok(())
}

/// Check if a systemd user service is currently active.
/// Returns true if the service is active (exit code 0), false otherwise.
pub async fn is_active(unit: &str) -> bool {
    debug!("Running: systemctl --user is-active {}", unit);

    let output = Command::new("systemctl")
        .args(["--user", "is-active", unit])
        .output()
        .await;

    match output {
        Ok(o) => o.status.success(),
        Err(e) => {
            warn!("Failed to run systemctl --user is-active {}: {}", unit, e);
            false
        }
    }
}

/// Get the main PID of a systemd user service.
/// Returns None if the service is not running or the PID cannot be determined.
pub async fn main_pid(unit: &str) -> Option<u32> {
    debug!("Running: systemctl --user show --property=MainPID {}", unit);

    let output = Command::new("systemctl")
        .args(["--user", "show", "--property=MainPID", unit])
        .output()
        .await;

    match output {
        Ok(o) if o.status.success() => {
            let stdout = String::from_utf8_lossy(&o.stdout);
            // Output is like "MainPID=12345\n"
            stdout
                .trim()
                .strip_prefix("MainPID=")
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|&pid| pid != 0)
        }
        Ok(_) => None,
        Err(e) => {
            warn!(
                "Failed to run systemctl --user show --property=MainPID {}: {}",
                unit, e
            );
            None
        }
    }
}

/// Get the full status text of a systemd user service.
pub async fn status_text(unit: &str) -> Result<String> {
    debug!("Running: systemctl --user status {}", unit);

    let output = Command::new("systemctl")
        .args(["--user", "status", unit])
        .output()
        .await
        .with_context(|| format!("failed to run systemctl --user status {}", unit))?;

    // systemctl status returns non-zero for inactive services, but still
    // produces useful output. We return stdout regardless of exit code.
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    Ok(stdout)
}
