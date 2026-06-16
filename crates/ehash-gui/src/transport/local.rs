use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use tokio::net::TcpStream;

use super::DaemonController;
use crate::supervisor::process::{is_pid_alive, ProcessController};
use crate::types::ServiceId;

pub struct LocalExecutor;

#[async_trait]
impl DaemonController for LocalExecutor {
    async fn start_service(
        &self,
        service: ServiceId,
        cmd: &str,
        args: &[String],
        env: &HashMap<String, String>,
        log_file: PathBuf,
    ) -> Result<u32> {
        let controller = ProcessController::spawn(service, cmd, args, env, None, log_file).await?;
        Ok(controller.pid().unwrap_or(0))
    }

    async fn stop_service(&self, pid: u32, grace_period: Duration) -> Result<()> {
        use nix::sys::signal::{self, Signal};
        use nix::unistd::Pid;

        let nix_pid = Pid::from_raw(pid as i32);
        let _ = signal::kill(nix_pid, Signal::SIGTERM);

        tokio::time::sleep(grace_period).await;

        if is_pid_alive(pid) {
            let _ = signal::kill(nix_pid, Signal::SIGKILL);
        }

        Ok(())
    }

    async fn is_alive(&self, pid: u32) -> Result<bool> {
        Ok(is_pid_alive(pid))
    }

    async fn health_check(&self, host: &str, port: u16) -> Result<bool> {
        let addr = format!("{}:{}", host, port);
        Ok(TcpStream::connect(&addr).await.is_ok())
    }
}
