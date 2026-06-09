//! Optional Iroh RPC endpoint for ehash-mint.
//!
//! When the `iroh-transport` feature is enabled, this module provides a
//! `MintRpcHandler` that implements the `EhashMintService` trait over Iroh,
//! allowing mobile/remote clients to interact with the mint via P2P RPC.

use std::path::Path;

use anyhow::Result;
use async_trait::async_trait;
use tracing::info;

use ehash_iroh::services::EhashMintService;
use ehash_iroh::types::{
    CheckPaymentRequest, CheckPaymentResponse, GenerateBolt11Request, GenerateBolt11Response,
    KeysetState, MeltExecuteRequest, MeltQuoteRequest, MeltQuoteResponse, MeltResult, PairAck,
    PairRequest, ServiceHealth, TokenBalance,
};
use ehash_iroh::{IrohConfig, IrohEndpoint};

/// RPC handler implementing `EhashMintService` for the mint daemon.
///
/// Currently returns stub/placeholder responses. Will be wired up to the
/// real `QuoteManager` and `KeysetLifecycleManager` in a future iteration.
pub struct MintRpcHandler;

#[async_trait]
impl EhashMintService for MintRpcHandler {
    async fn get_balance(&self) -> Result<TokenBalance> {
        Ok(TokenBalance {
            total_ehash: 0,
            tranches: vec![],
            estimated_sats: 0,
        })
    }

    async fn get_keyset_states(&self) -> Result<Vec<KeysetState>> {
        Ok(vec![])
    }

    async fn create_melt_quote(&self, _req: MeltQuoteRequest) -> Result<MeltQuoteResponse> {
        Ok(MeltQuoteResponse {
            quote_id: String::new(),
            amount: 0,
            fee_reserve: 0,
            expiry: 0,
        })
    }

    async fn execute_melt(&self, _req: MeltExecuteRequest) -> Result<MeltResult> {
        Ok(MeltResult {
            state: "pending".into(),
            sat_amount: 0,
            payment_preimage: None,
        })
    }

    async fn health_check(&self) -> Result<ServiceHealth> {
        Ok(ServiceHealth {
            service: "ehash-mint".into(),
            healthy: true,
            uptime_secs: 0,
            version: env!("CARGO_PKG_VERSION").into(),
        })
    }

    async fn pair(&self, _req: PairRequest) -> Result<PairAck> {
        Ok(PairAck {
            daemon_name: "ehash-mint".into(),
            node_id: String::new(),
            version: env!("CARGO_PKG_VERSION").into(),
            status: ServiceHealth {
                service: "ehash-mint".into(),
                healthy: true,
                uptime_secs: 0,
                version: env!("CARGO_PKG_VERSION").into(),
            },
        })
    }

    async fn generate_bolt11(
        &self,
        _req: GenerateBolt11Request,
    ) -> Result<GenerateBolt11Response> {
        // Stub: real implementation will delegate to LDK invoice generation.
        Ok(GenerateBolt11Response {
            bolt11: "lnbc1stub".into(),
            payment_hash: "0000000000000000000000000000000000000000000000000000000000000000"
                .into(),
        })
    }

    async fn check_payment(&self, _req: CheckPaymentRequest) -> Result<CheckPaymentResponse> {
        // Stub: real implementation will query LDK payment state.
        Ok(CheckPaymentResponse {
            settled: false,
            preimage: None,
        })
    }
}

/// Start the Iroh RPC endpoint for the mint.
///
/// Loads or generates an identity key from `config_dir`, binds the endpoint,
/// and logs the NodeId for pairing. The actual accept loop integration will
/// be added in a future iteration.
pub async fn start_iroh_endpoint(config_dir: &Path) -> Result<()> {
    let config = IrohConfig::default();
    let endpoint = IrohEndpoint::bind(config_dir, &config).await?;

    info!(
        node_id = %endpoint.node_id(),
        "Iroh RPC endpoint started for ehash-mint"
    );

    // TODO: Wire up accept loop with MintRpcHandler dispatch.
    // For now, the endpoint is created and the NodeId is logged so that
    // mobile clients can discover this mint for pairing.

    Ok(())
}
