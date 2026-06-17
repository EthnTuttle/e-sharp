use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::process::Command;
use tracing::{debug, info, warn};

use crate::types::{Network, ServiceId, SlotId};

/// Returns the path to the user systemd unit directory (~/.config/systemd/user/).
pub fn unit_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".to_string());
    PathBuf::from(home)
        .join(".config")
        .join("systemd")
        .join("user")
}

/// Returns the systemd unit name for a given slot and service.
/// Format: "ehash-{slot}-{service_name}.service"
pub fn unit_name(slot: SlotId, service: ServiceId) -> String {
    format!("ehash-{}-{}.service", slot, service.name())
}

/// Returns true if this service is wallet-bearing (holds keys/funds).
fn is_wallet_bearing(service: ServiceId) -> bool {
    matches!(service, ServiceId::EhashMint | ServiceId::Lnd | ServiceId::Cln)
}

/// Generate a systemd unit file for the given service.
///
/// For wallet-bearing services on non-regtest networks, Restart is set to `no`
/// to require operator intervention after a crash (protecting funds).
/// All other services use `Restart=on-failure` with `RestartSec=2s`.
pub fn generate_unit_file(
    slot: SlotId,
    service: ServiceId,
    network: Network,
    cmd: &str,
    args: &[String],
    env: &HashMap<String, String>,
    work_dir: Option<&PathBuf>,
    description: &str,
) -> String {
    let name = unit_name(slot, service);
    // Strip the .service suffix for the syslog identifier
    let syslog_id = name.trim_end_matches(".service");

    // Build ExecStart line: command followed by all arguments
    let exec_start = if args.is_empty() {
        cmd.to_string()
    } else {
        format!("{} {}", cmd, args.join(" "))
    };

    // Build Environment lines
    let env_lines: String = env
        .iter()
        .map(|(k, v)| format!("Environment=\"{}={}\"", k, v))
        .collect::<Vec<_>>()
        .join("\n");

    // WorkingDirectory line (optional)
    let work_dir_line = match work_dir {
        Some(dir) => format!("WorkingDirectory={}", dir.display()),
        None => String::new(),
    };

    // Restart policy: wallet-bearing services on non-regtest get Restart=no
    let (restart_line, restart_sec_line) =
        if is_wallet_bearing(service) && network != Network::Regtest {
            ("Restart=no".to_string(), String::new())
        } else {
            (
                "Restart=on-failure".to_string(),
                "RestartSec=2s".to_string(),
            )
        };

    // Assemble the [Service] section body
    let mut service_lines = Vec::new();
    service_lines.push("Type=simple".to_string());
    service_lines.push(format!("ExecStart={}", exec_start));
    if !env_lines.is_empty() {
        service_lines.push(env_lines);
    }
    if !work_dir_line.is_empty() {
        service_lines.push(work_dir_line);
    }
    service_lines.push(restart_line);
    if !restart_sec_line.is_empty() {
        service_lines.push(restart_sec_line);
    }
    service_lines.push("StandardOutput=journal".to_string());
    service_lines.push("StandardError=journal".to_string());
    service_lines.push(format!("SyslogIdentifier={}", syslog_id));

    format!(
        "[Unit]\n\
         Description={}\n\
         After=network.target\n\
         \n\
         [Service]\n\
         {}\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        description,
        service_lines.join("\n"),
    )
}

/// Install a systemd unit file for the given slot/service and reload the daemon.
///
/// Creates the unit directory if it does not exist, writes the unit file,
/// then runs `systemctl --user daemon-reload`.
pub async fn install_unit(slot: SlotId, service: ServiceId, content: &str) -> Result<()> {
    let dir = unit_dir();
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create unit directory: {}", dir.display()))?;

    let name = unit_name(slot, service);
    let path = dir.join(&name);

    std::fs::write(&path, content)
        .with_context(|| format!("failed to write unit file: {}", path.display()))?;

    info!("Installed systemd unit file: {}", path.display());

    daemon_reload().await?;

    Ok(())
}

/// Remove a systemd unit: stop the service, delete the unit file, and reload.
pub async fn remove_unit(slot: SlotId, service: ServiceId) -> Result<()> {
    let name = unit_name(slot, service);
    let path = unit_dir().join(&name);

    // Stop the service first (ignore errors if it's not running)
    let stop_output = Command::new("systemctl")
        .args(["--user", "stop", &name])
        .output()
        .await
        .context("failed to run systemctl --user stop")?;

    if !stop_output.status.success() {
        let stderr = String::from_utf8_lossy(&stop_output.stderr);
        warn!(
            "systemctl --user stop {} returned non-zero (may not be running): {}",
            name, stderr
        );
    } else {
        info!("Stopped systemd unit: {}", name);
    }

    // Remove the unit file
    if path.exists() {
        std::fs::remove_file(&path)
            .with_context(|| format!("failed to remove unit file: {}", path.display()))?;
        info!("Removed unit file: {}", path.display());
    } else {
        warn!("Unit file does not exist, nothing to remove: {}", path.display());
    }

    daemon_reload().await?;

    Ok(())
}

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

/// Start a systemd user service for the given slot and service.
pub async fn start(slot: SlotId, service: ServiceId) -> Result<()> {
    let name = unit_name(slot, service);
    debug!("Running: systemctl --user start {}", name);

    let output = Command::new("systemctl")
        .args(["--user", "start", &name])
        .output()
        .await
        .with_context(|| format!("failed to run systemctl --user start {}", name))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("systemctl --user start {} failed: {}", name, stderr);
    }

    info!("Started systemd unit: {}", name);
    Ok(())
}

/// Stop a systemd user service for the given slot and service.
pub async fn stop(slot: SlotId, service: ServiceId) -> Result<()> {
    let name = unit_name(slot, service);
    debug!("Running: systemctl --user stop {}", name);

    let output = Command::new("systemctl")
        .args(["--user", "stop", &name])
        .output()
        .await
        .with_context(|| format!("failed to run systemctl --user stop {}", name))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("systemctl --user stop {} failed: {}", name, stderr);
    }

    info!("Stopped systemd unit: {}", name);
    Ok(())
}

/// Restart a systemd user service for the given slot and service.
pub async fn restart(slot: SlotId, service: ServiceId) -> Result<()> {
    let name = unit_name(slot, service);
    debug!("Running: systemctl --user restart {}", name);

    let output = Command::new("systemctl")
        .args(["--user", "restart", &name])
        .output()
        .await
        .with_context(|| format!("failed to run systemctl --user restart {}", name))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("systemctl --user restart {} failed: {}", name, stderr);
    }

    info!("Restarted systemd unit: {}", name);
    Ok(())
}

/// Check if a systemd user service is currently active.
/// Returns true if the service is active (exit code 0), false otherwise.
pub async fn is_active(slot: SlotId, service: ServiceId) -> bool {
    let name = unit_name(slot, service);
    debug!("Running: systemctl --user is-active {}", name);

    let output = Command::new("systemctl")
        .args(["--user", "is-active", &name])
        .output()
        .await;

    match output {
        Ok(o) => o.status.success(),
        Err(e) => {
            warn!("Failed to run systemctl --user is-active {}: {}", name, e);
            false
        }
    }
}

/// Get the main PID of a systemd user service.
/// Returns None if the service is not running or the PID cannot be determined.
pub async fn main_pid(slot: SlotId, service: ServiceId) -> Option<u32> {
    let name = unit_name(slot, service);
    debug!("Running: systemctl --user show --property=MainPID {}", name);

    let output = Command::new("systemctl")
        .args(["--user", "show", "--property=MainPID", &name])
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
                name, e
            );
            None
        }
    }
}

/// Get the full status text of a systemd user service.
pub async fn status_text(slot: SlotId, service: ServiceId) -> Result<String> {
    let name = unit_name(slot, service);
    debug!("Running: systemctl --user status {}", name);

    let output = Command::new("systemctl")
        .args(["--user", "status", &name])
        .output()
        .await
        .with_context(|| format!("failed to run systemctl --user status {}", name))?;

    // systemctl status returns non-zero for inactive services, but still
    // produces useful output. We return stdout regardless of exit code.
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    Ok(stdout)
}
