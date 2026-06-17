use anyhow::{Context, Result};
use tokio::process::Command;
use tracing::{debug, info, warn};

#[derive(Debug, Clone, PartialEq)]
pub enum UnitFileState {
    Enabled,
    Disabled,
    NotFound,
    Error(String),
}

/// Check whether a systemd user unit file is installed and its enablement state.
pub async fn unit_file_state(unit: &str) -> UnitFileState {
    debug!("Running: systemctl --user list-unit-files {}", unit);

    let output = Command::new("systemctl")
        .args(["--user", "list-unit-files", unit])
        .output()
        .await;

    match output {
        Ok(o) => {
            if !o.status.success() {
                return UnitFileState::NotFound;
            }
            let stdout = String::from_utf8_lossy(&o.stdout);
            // Output format is a table with header and footer lines.
            // Look for a line containing the unit name and its state.
            for line in stdout.lines() {
                if line.contains(unit) {
                    if line.contains("enabled") {
                        return UnitFileState::Enabled;
                    } else if line.contains("disabled") {
                        return UnitFileState::Disabled;
                    }
                }
            }
            UnitFileState::NotFound
        }
        Err(e) => {
            warn!("Failed to run systemctl --user list-unit-files {}: {}", unit, e);
            UnitFileState::Error(e.to_string())
        }
    }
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

/// Check if a systemd user service is currently active.
/// Returns true if the service is active (exit code 0), false otherwise.
pub async fn is_active(unit: &str) -> bool {
    active_state(unit).await.as_deref() == Some("active")
}

/// Get the ActiveState property of a systemd user service.
/// Returns None if the service doesn't exist or systemctl fails.
pub async fn active_state(unit: &str) -> Option<String> {
    debug!("Running: systemctl --user show --property=ActiveState {}", unit);

    let output = Command::new("systemctl")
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
            warn!("Failed to get ActiveState for {}: {}", unit, e);
            None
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

