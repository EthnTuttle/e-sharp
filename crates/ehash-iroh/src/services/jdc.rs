//! EhashJdcService trait definition.

use anyhow::Result;
use async_trait::async_trait;

use crate::types::{MiningStatus, PairAck, PairRequest, ServiceHealth};

/// RPC service trait for the ehash JDC daemon.
#[async_trait]
pub trait EhashJdcService: Send + Sync + 'static {
    /// Get the current mining status.
    async fn get_mining_status(&self) -> Result<MiningStatus>;

    /// Health check.
    async fn health_check(&self) -> Result<ServiceHealth>;

    /// Pair a new client.
    async fn pair(&self, req: PairRequest) -> Result<PairAck>;
}
