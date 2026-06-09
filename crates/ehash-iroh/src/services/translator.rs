//! EhashTranslatorService trait definition.

use anyhow::Result;
use async_trait::async_trait;

use crate::types::ServiceHealth;

/// Translator status information.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct TranslatorStatus {
    pub connected_miners: u32,
    pub upstream_connected: bool,
    pub uptime_secs: u64,
}

/// RPC service trait for the ehash Translator daemon.
#[async_trait]
pub trait EhashTranslatorService: Send + Sync + 'static {
    /// Get translator status.
    async fn get_status(&self) -> Result<TranslatorStatus>;

    /// Health check.
    async fn health_check(&self) -> Result<ServiceHealth>;
}
