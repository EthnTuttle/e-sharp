//! SSH-based remote systemd supervisor.
//!
//! Provides the same operations as the local `systemd` module but executes
//! them on a remote host via an `openssh::Session`.

use std::sync::Arc;

use anyhow::{Context, Result};
use openssh::{Child, Session, Stdio};
use tokio::io::AsyncRead;
use tracing::{debug, info, warn};

/// A live remote `journalctl -f` child owning a clone of the shared session.
/// The caller MUST keep this alive for as long as it reads the stream: dropping
/// it drops the underlying `EstablishedSession`, which EOFs stdout immediately.
pub type LogChild = Child<Arc<Session>>;

/// Start a systemd user service on the remote host.
///
/// The outer `Result` reflects the SSH *transport*: `Err` only on a connection
/// failure (→ host Unreachable). The inner `Result` reflects the *unit*: `Err`
/// with stderr when `systemctl start` ran but exited non-zero (→ a normal unit
/// failure, NOT a dead host). This split is what keeps a bad remote unit from
/// being misread as the whole host going offline.
pub async fn ssh_start_unit(session: &Session, unit: &str) -> Result<std::result::Result<(), String>> {
    debug!("SSH: systemctl --user start {}", unit);

    let output = session
        .command("systemctl")
        .args(["--user", "start", unit])
        .output()
        .await
        .with_context(|| format!("SSH: failed to run systemctl --user start {}", unit))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        warn!("SSH: systemctl --user start {} failed: {}", unit, stderr);
        return Ok(Err(stderr));
    }

    info!("SSH: started systemd unit: {}", unit);
    Ok(Ok(()))
}

/// Stop a systemd user service on the remote host. See [`ssh_start_unit`] for
/// the outer (transport) vs inner (unit) `Result` split.
pub async fn ssh_stop_unit(session: &Session, unit: &str) -> Result<std::result::Result<(), String>> {
    debug!("SSH: systemctl --user stop {}", unit);

    let output = session
        .command("systemctl")
        .args(["--user", "stop", unit])
        .output()
        .await
        .with_context(|| format!("SSH: failed to run systemctl --user stop {}", unit))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        warn!("SSH: systemctl --user stop {} failed: {}", unit, stderr);
        return Ok(Err(stderr));
    }

    info!("SSH: stopped systemd unit: {}", unit);
    Ok(Ok(()))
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
/// Returns the live `journalctl --user -f -u <unit>` [`LogChild`] together with
/// an `AsyncRead` over its stdout. The child owns a clone of the shared
/// `Arc<Session>`, and **must be kept alive** by the caller for the lifetime of
/// the stream — dropping it drops the underlying mux `EstablishedSession`, which
/// makes stdout EOF immediately (openssh-mux-client documents this explicitly).
pub async fn ssh_stream_logs(
    session: &Arc<Session>,
    unit: &str,
) -> Result<(LogChild, impl AsyncRead + Unpin)> {
    debug!("SSH: journalctl --user -f -u {}", unit);

    let mut child = Session::arc_command(session.clone(), "journalctl")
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

    Ok((child, stdout))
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

/// Like [`ssh_active_state`] but surfaces transport errors as `Err` instead of
/// folding them into `None`. This lets the supervisor distinguish "host answered,
/// unit inactive" (`Ok(None)`) from "SSH transport failed" (`Err`, → Unreachable).
pub async fn ssh_active_state_res(session: &Session, unit: &str) -> Result<Option<String>> {
    debug!("SSH: systemctl --user show --property=ActiveState {}", unit);

    let output = session
        .command("systemctl")
        .args(["--user", "show", "--property=ActiveState", unit])
        .output()
        .await
        .with_context(|| format!("SSH: ActiveState {}", unit))?;

    if !output.status.success() {
        return Ok(None);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout
        .trim()
        .strip_prefix("ActiveState=")
        .map(|s| s.to_string()))
}

/// Dedicated control-socket directory for hashboard's SSH masters, so we can
/// deterministically reap orphans left by a previous non-graceful exit.
fn control_dir() -> std::path::PathBuf {
    let base = std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("hashboard-ssh")
}

/// Reap orphaned mux masters from a previous run before we open a new one.
///
/// GUI apps typically die by signal (SIGKILL/SIGTERM), which bypasses
/// `Session::drop`, so a master launched with active `-L` forwards keeps our
/// fixed local ports (18xxx) bound forever. Any new master then fails to bind
/// with EADDRINUSE. We own a dedicated control dir; for each stale `*/master`
/// socket in it we send `ssh -S <sock> -O exit`, freeing those ports, then
/// remove the directory.
async fn reap_stale_masters(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let sock = entry.path().join("master");
        if sock.exists() {
            // Best-effort: tell the master to exit (frees its forwarded ports).
            let _ = tokio::process::Command::new("ssh")
                .args(["-S"])
                .arg(&sock)
                .arg("-O")
                .arg("exit")
                .arg("hashboard-reap") // destination is ignored for -O exit
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .await;
        }
        let _ = std::fs::remove_dir_all(entry.path());
    }
}

/// Connect to a remote host, returning an `openssh::Session`.
///
/// Uses the system SSH agent and default key discovery. The destination
/// should be in the form `user@host` or just `host` (uses current user).
///
/// `ControlPersist` is disabled so the master exits when this `Session` drops.
/// Because a signal-killed GUI bypasses that drop, we also reap orphaned masters
/// from a dedicated control dir first — otherwise their leaked `-L` forwards
/// keep our fixed local ports bound and every reconnect's `request_port_forward`
/// fails with EADDRINUSE.
pub async fn connect(destination: &str) -> Result<Session> {
    info!("Opening SSH session to {}", destination);
    let dir = control_dir();
    let _ = std::fs::create_dir_all(&dir);
    reap_stale_masters(&dir).await;
    let session = openssh::SessionBuilder::default()
        .known_hosts_check(openssh::KnownHosts::Accept)
        .control_persist(openssh::ControlPersist::ClosedAfterInitialConnection)
        .control_directory(&dir)
        .connect_mux(destination)
        .await
        .with_context(|| format!("failed to open SSH session to {}", destination))?;
    Ok(session)
}
