pub mod local;
#[cfg(feature = "iroh")]
pub mod iroh;
#[cfg(feature = "ssh")]
pub mod ssh;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;

use crate::types::ServiceId;

#[async_trait]
pub trait DaemonController: Send + Sync {
    async fn start_service(
        &self,
        service: ServiceId,
        cmd: &str,
        args: &[String],
        env: &HashMap<String, String>,
        log_file: PathBuf,
    ) -> Result<u32>; // returns PID

    async fn stop_service(&self, pid: u32, grace_period: Duration) -> Result<()>;

    async fn is_alive(&self, pid: u32) -> Result<bool>;

    async fn health_check(&self, host: &str, port: u16) -> Result<bool>;
}
