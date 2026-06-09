//! EhashMintService trait definition.

use anyhow::Result;
use async_trait::async_trait;

use crate::types::{
    CheckPaymentRequest, CheckPaymentResponse, GenerateBolt11Request, GenerateBolt11Response,
    KeysetState, MeltExecuteRequest, MeltQuoteRequest, MeltQuoteResponse, MeltResult, PairAck,
    PairRequest, ServiceHealth, TokenBalance,
};

/// RPC service trait for the ehash Mint daemon.
#[async_trait]
pub trait EhashMintService: Send + Sync + 'static {
    /// Get the aggregate token balance.
    async fn get_balance(&self) -> Result<TokenBalance>;

    /// Get the state of all keysets.
    async fn get_keyset_states(&self) -> Result<Vec<KeysetState>>;

    /// Create a melt quote.
    async fn create_melt_quote(&self, req: MeltQuoteRequest) -> Result<MeltQuoteResponse>;

    /// Execute a melt (redeem tokens for sats via Lightning).
    async fn execute_melt(&self, req: MeltExecuteRequest) -> Result<MeltResult>;

    /// Health check.
    async fn health_check(&self) -> Result<ServiceHealth>;

    /// Pair a new client.
    async fn pair(&self, req: PairRequest) -> Result<PairAck>;

    /// Generate a BOLT11 invoice (for LNURL-pay proxy flow).
    async fn generate_bolt11(&self, req: GenerateBolt11Request) -> Result<GenerateBolt11Response>;

    /// Check whether a Lightning payment has settled.
    async fn check_payment(&self, req: CheckPaymentRequest) -> Result<CheckPaymentResponse>;
}
