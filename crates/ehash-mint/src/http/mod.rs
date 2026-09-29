//! HTTP server for the Cashu API.
//!
//! This module provides the HTTP server that exposes the standard Cashu NUT
//! endpoints for token operations, plus the custom ehash payment method.

pub mod boltz;
mod bolt12;
mod iroh_info;
mod keyset_lifecycle;
mod ldk_management;
pub mod lnurl;
mod lnurl_management;
mod nut28;
pub mod swap_guard;
mod tranche_config;

use crate::config::MintConfig;
use crate::error::{Error, Result};
use crate::keyset::KeysetLifecycleManager;
use crate::ldk::Bolt12State;
use crate::mint::QuoteManager;

use cdk::mint::Mint;
use cdk_axum::create_mint_router;
use tower_http::compression::CompressionLayer;
use tower_http::trace::TraceLayer;

use axum::routing::{get, post};
use axum::Router;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::info;

pub use boltz::BoltzState;
pub use bolt12::{Bolt12ErrorResponse, Bolt12OfferResponse};
pub use iroh_info::{IrohInfoState, IrohPairingState, PairTokenResponse};
pub use keyset_lifecycle::{
    KeysetLifecycleInfo, KeysetLifecycleResponse, KeysetLifecycleState, MeltInfoResponse,
    MeltPreviewRequest, MeltPreviewResponse,
};
pub use ldk_management::LdkManagementState;
pub use lnurl::LnurlState;
pub use nut28::{
    PostMintQuotesByPubkeyRequest, PostMintQuotesByPubkeyResponse, INVALID_SIGNATURE_ERROR_CODE,
};
pub use tranche_config::{TrancheConfigResponse, TrancheEntry};
pub(crate) use nut28::unit_filter_matches;

/// HTTP server for the Cashu mint API.
pub struct HttpServer {
    /// Listen address
    addr: SocketAddr,
    /// The CDK mint
    mint: Arc<Mint>,
    /// Quote manager for NUT-28 queries
    quote_manager: Arc<QuoteManager>,
    /// Keyset lifecycle manager
    keyset_manager: Option<Arc<KeysetLifecycleManager>>,
    /// BOLT12 state for offer endpoint
    bolt12_state: Option<Bolt12State>,
    /// LNURL-pay state for Lightning Address endpoints
    lnurl_state: Option<LnurlState>,
    /// LDK management state for channel/peer management endpoints
    ldk_management_state: Option<LdkManagementState>,
    /// Iroh connectivity info state (populated after Iroh endpoint binds)
    iroh_info_state: Option<IrohInfoState>,
    /// Iroh operator pairing state (shares the accept loop's AdmissionPolicy)
    iroh_pairing_state: Option<IrohPairingState>,
    /// Boltz swap state for liquidity management
    boltz_state: Option<BoltzState>,
}

impl HttpServer {
    /// Create a new HTTP server.
    pub fn new(config: &MintConfig, mint: Arc<Mint>, quote_manager: Arc<QuoteManager>) -> Self {
        let addr: SocketAddr = format!("{}:{}", config.listen_host, config.listen_port)
            .parse()
            .expect("Invalid listen address");

        Self {
            addr,
            mint,
            quote_manager,
            keyset_manager: None,
            bolt12_state: None,
            lnurl_state: None,
            ldk_management_state: None,
            iroh_info_state: None,
            iroh_pairing_state: None,
            boltz_state: None,
        }
    }

    /// Set the keyset lifecycle manager for lifecycle endpoints.
    pub fn with_keyset_manager(mut self, manager: Arc<KeysetLifecycleManager>) -> Self {
        self.keyset_manager = Some(manager);
        self
    }

    /// Set the BOLT12 state for the offer endpoint.
    pub fn with_bolt12_state(mut self, state: Bolt12State) -> Self {
        self.bolt12_state = Some(state);
        self
    }

    /// Set the LNURL-pay state for Lightning Address endpoints.
    pub fn with_lnurl_state(mut self, state: LnurlState) -> Self {
        self.lnurl_state = Some(state);
        self
    }

    /// Set the LDK management state for channel/peer management endpoints.
    pub fn with_ldk_management_state(mut self, state: LdkManagementState) -> Self {
        self.ldk_management_state = Some(state);
        self
    }

    /// Set the Iroh info state (async-populated after Iroh endpoint starts).
    pub fn with_iroh_info_state(mut self, state: IrohInfoState) -> Self {
        self.iroh_info_state = Some(state);
        self
    }

    /// Set the Iroh operator pairing state (mints pair tokens via the shared
    /// admission policy).
    pub fn with_iroh_pairing_state(mut self, state: IrohPairingState) -> Self {
        self.iroh_pairing_state = Some(state);
        self
    }

    /// Set the Boltz swap state for liquidity management endpoints.
    pub fn with_boltz_state(mut self, state: BoltzState) -> Self {
        self.boltz_state = Some(state);
        self
    }

    /// Run the HTTP server.
    ///
    /// This starts the axum server and blocks until shutdown.
    pub async fn run(self) -> Result<()> {
        info!("Starting HTTP server at {}", self.addr);

        // Create the CDK mint router with "ehash" custom payment method
        // This creates /v1/mint/quote/ehash and /v1/mint/ehash endpoints
        let cdk_router = create_mint_router(Arc::clone(&self.mint), vec!["ehash".to_string()])
            .await
            .map_err(|e| Error::Http(e.to_string()))?;

        // Create our NUT-28 router with AppState
        let nut28_state = AppState {
            quote_manager: Arc::clone(&self.quote_manager),
        };
        let nut28_router: Router = Router::new()
            .route(
                "/v1/mint/quote/ehash/pubkey",
                post(nut28::post_mint_quotes_by_pubkey),
            )
            .with_state(nut28_state);

        // Create keyset lifecycle router if manager is provided
        let keyset_router: Option<Router> = self.keyset_manager.as_ref().map(|manager| {
            let keyset_state = KeysetLifecycleState {
                manager: Arc::clone(manager),
            };
            Router::new()
                .route(
                    "/v1/keysets/lifecycle",
                    get(keyset_lifecycle::get_keysets_lifecycle),
                )
                .route(
                    "/v1/keysets/lifecycle/{keyset_id}",
                    get(keyset_lifecycle::get_keyset_lifecycle),
                )
                .route(
                    "/v1/keysets/melt/preview",
                    post(keyset_lifecycle::post_melt_preview),
                )
                .route("/v1/tranches", get(tranche_config::get_tranches))
                .with_state(keyset_state)
        });

        // Create BOLT12 router if state is provided
        let bolt12_router: Option<Router> = self.bolt12_state.map(|state| {
            Router::new()
                .route("/v1/info/bolt12-offer", get(bolt12::get_bolt12_offer))
                .with_state(state)
        });

        // Create LNURL-pay router if state is provided
        let lnurl_mgmt_state = self.lnurl_state.clone();
        let lnurl_router: Option<Router> = self.lnurl_state.map(|state| {
            Router::new()
                .route(
                    "/.well-known/lnurlp/{name}",
                    get(lnurl::get_lnurlp_wellknown),
                )
                .route("/lnurlp/callback/{name}", get(lnurl::get_lnurlp_callback))
                .route(
                    "/lnurlp/verify/{name}/{payment_hash}",
                    get(lnurl::get_lnurlp_verify),
                )
                .with_state(state)
        });

        // Merge the routers - CDK router first, then our custom routes
        let mut app = cdk_router.merge(nut28_router);
        if let Some(keyset_router) = keyset_router {
            app = app.merge(keyset_router);
        }
        if let Some(bolt12_router) = bolt12_router {
            app = app.merge(bolt12_router);
        }
        if let Some(lnurl_router) = lnurl_router {
            app = app.merge(lnurl_router);
        }
        if let Some(state) = self.ldk_management_state {
            app = app.merge(ldk_management::ldk_management_routes(state));
        }
        if let Some(state) = lnurl_mgmt_state {
            app = app.merge(lnurl_management::lnurl_management_routes(state));
        }
        if let Some(state) = self.iroh_info_state {
            app = app.merge(
                Router::new()
                    .route("/v1/iroh/info", get(iroh_info::get_iroh_info))
                    .with_state(state),
            );
        }
        if let Some(state) = self.iroh_pairing_state {
            app = app.merge(
                Router::new()
                    .route("/v1/iroh/pair-token", post(iroh_info::post_iroh_pair_token))
                    .with_state(state),
            );
        }
        if let Some(state) = self.boltz_state {
            app = app.merge(boltz::boltz_routes(state));
        }
        // Swap guard: POST /v1/swap inputs must be on their unit's Active
        // keyset, so a Melting or Calculating cohort cannot swap into the
        // live one.
        if let Some(manager) = &self.keyset_manager {
            app = app.layer(axum::middleware::from_fn_with_state(
                Arc::clone(manager.store()),
                swap_guard::guard_swap,
            ));
        }
        let app = app
            .layer(TraceLayer::new_for_http())
            .layer(CompressionLayer::new());

        // Create TCP listener
        let listener = TcpListener::bind(self.addr)
            .await
            .map_err(|e| Error::Http(format!("Failed to bind HTTP server: {}", e)))?;

        info!("HTTP server listening on {}", self.addr);

        // Serve with peer addresses, which the loopback guard on the LDK
        // management routes reads.
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .map_err(|e| Error::Http(format!("HTTP server error: {}", e)))?;

        Ok(())
    }
}

/// Shared application state for HTTP handlers.
#[derive(Clone)]
pub struct AppState {
    /// Quote manager for NUT-28 queries
    pub quote_manager: Arc<QuoteManager>,
}
