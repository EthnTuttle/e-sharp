use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use nix::sys::signal::{self, Signal};
use nix::unistd::Pid;
use tokio::process::{Child, Command};
use tokio::time::timeout;
use tracing::{error, info, warn};

use crate::types::ServiceId;

pub struct ProcessController {
    service: ServiceId,
    child: Option<Child>,
    pid: Option<u32>,
    log_file: PathBuf,
}

impl ProcessController {
    /// Create a ProcessController for an already-running process (adopted from a previous session).
    /// There is no Child handle — we can only monitor and signal by PID.
    pub fn adopt(service: ServiceId, pid: u32, log_file: PathBuf) -> Self {
        Self {
            service,
            child: None,
            pid: Some(pid),
            log_file,
        }
    }

    pub async fn spawn(
        service: ServiceId,
        cmd: &str,
        args: &[String],
        env: &HashMap<String, String>,
        work_dir: Option<&PathBuf>,
        log_file: PathBuf,
    ) -> Result<Self> {
        info!(
            "Spawning {} ({}): {} {:?}",
            service.display_name(),
            service.name(),
            cmd,
            args
        );

        let log_out = std::fs::File::create(&log_file)
            .with_context(|| format!("Failed to create log file: {}", log_file.display()))?;
        let log_err = log_out.try_clone()?;

        let mut command = Command::new(cmd);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(log_out)
            .stderr(log_err)
            .kill_on_drop(false);

        // process_group(0) — isolate from parent so daemons survive GUI death
        unsafe {
            command.pre_exec(|| {
                nix::unistd::setpgid(nix::unistd::Pid::from_raw(0), nix::unistd::Pid::from_raw(0))
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
                Ok(())
            });
        }

        for (key, value) in env {
            command.env(key, value);
        }

        if let Some(dir) = work_dir {
            command.current_dir(dir);
        }

        let child = command.spawn().with_context(|| {
            format!("Failed to spawn {}: {}", service.display_name(), cmd)
        })?;

        let pid = child.id();
        info!(
            "{} spawned with PID {:?}",
            service.display_name(),
            pid
        );

        Ok(Self {
            service,
            child: Some(child),
            pid,
            log_file,
        })
    }

    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    pub fn log_file(&self) -> &PathBuf {
        &self.log_file
    }

    pub fn service(&self) -> ServiceId {
        self.service
    }

    pub fn is_alive(&self) -> bool {
        if let Some(pid) = self.pid {
            signal::kill(Pid::from_raw(pid as i32), None).is_ok()
        } else {
            false
        }
    }

    pub async fn stop(&mut self, grace_period: Duration) -> Result<()> {
        let Some(pid) = self.pid else {
            return Ok(());
        };

        info!("Stopping {} (PID {})", self.service.display_name(), pid);

        let nix_pid = Pid::from_raw(pid as i32);
        if let Err(e) = signal::kill(nix_pid, Signal::SIGTERM) {
            warn!(
                "Failed to send SIGTERM to {}: {}",
                self.service.display_name(),
                e
            );
            // If we can't even signal it, it's likely already dead
            self.child = None;
            return Ok(());
        }

        // If we have a child handle, wait on it; otherwise poll PID liveness.
        if let Some(ref mut child) = self.child {
            match timeout(grace_period, child.wait()).await {
                Ok(Ok(status)) => {
                    info!(
                        "{} exited gracefully: {}",
                        self.service.display_name(),
                        status
                    );
                    self.child = None;
                    return Ok(());
                }
                Ok(Err(e)) => {
                    warn!("Error waiting for {}: {}", self.service.display_name(), e);
                }
                Err(_) => {
                    warn!(
                        "{} did not exit within {:?}, sending SIGKILL",
                        self.service.display_name(),
                        grace_period
                    );
                }
            }
        } else {
            // Adopted process: poll for exit
            let poll_result = timeout(grace_period, async {
                loop {
                    if signal::kill(nix_pid, None).is_err() {
                        return; // process exited
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
            .await;

            if poll_result.is_ok() {
                info!(
                    "{} (adopted, PID {}) exited gracefully",
                    self.service.display_name(),
                    pid
                );
                return Ok(());
            }
            warn!(
                "{} (adopted) did not exit within {:?}, sending SIGKILL",
                self.service.display_name(),
                grace_period
            );
        }

        if let Err(e) = signal::kill(nix_pid, Signal::SIGKILL) {
            warn!(
                "Failed to send SIGKILL to {}: {}",
                self.service.display_name(),
                e
            );
        }

        if let Some(ref mut child) = self.child {
            let kill_timeout = Duration::from_secs(5);
            match timeout(kill_timeout, child.wait()).await {
                Ok(Ok(status)) => {
                    info!("{} killed: {}", self.service.display_name(), status);
                }
                Ok(Err(e)) => {
                    error!(
                        "Error waiting for {} after SIGKILL: {}",
                        self.service.display_name(),
                        e
                    );
                }
                Err(_) => {
                    error!(
                        "{} did not exit after SIGKILL within {:?}",
                        self.service.display_name(),
                        kill_timeout
                    );
                }
            }
        } else {
            // Adopted: poll for death after SIGKILL
            let kill_timeout = Duration::from_secs(5);
            let _ = timeout(kill_timeout, async {
                loop {
                    if signal::kill(nix_pid, None).is_err() {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
            .await;
        }

        self.child = None;
        Ok(())
    }
}

pub fn is_pid_alive(pid: u32) -> bool {
    signal::kill(Pid::from_raw(pid as i32), None).is_ok()
}

pub fn validate_pid(pid: u32, expected_name: &str) -> bool {
    let cmdline_path = format!("/proc/{}/cmdline", pid);
    match std::fs::read_to_string(&cmdline_path) {
        Ok(cmdline) => cmdline.contains(expected_name),
        Err(_) => false,
    }
}
