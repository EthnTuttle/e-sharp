//! HTTP server for the Cashu API.
//!
//! This module provides the HTTP server that exposes the standard Cashu NUT
//! endpoints for token operations, plus the custom ehash payment method.

mod bolt12;
mod keyset_lifecycle;
mod nut28;

use crate::config::MintConfig;
use crate::error::{Error, Result};
use crate::keyset::KeysetLifecycleManager;
use crate::ldk::Bolt12State;
use crate::mint::QuoteManager;

use cdk::mint::Mint;
use cdk_axum::create_mint_router;
use tower_http::compression::CompressionLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;
use tower_governor::GovernorLayer;
use tower_governor::governor::GovernorConfigBuilder;
use tower_governor::key_extractor::SmartIpKeyExtractor;

use crate::config::RateLimitConfig;

use axum::routing::{get, post};
use axum::Router;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::info;

pub use bolt12::{Bolt12ErrorResponse, Bolt12OfferResponse};
pub use keyset_lifecycle::{
    KeysetLifecycleInfo, KeysetLifecycleResponse, KeysetLifecycleState, MeltInfoResponse,
    MeltPreviewRequest, MeltPreviewResponse,
};
pub use nut28::{
    PostMintQuotesByPubkeyRequest, PostMintQuotesByPubkeyResponse, INVALID_SIGNATURE_ERROR_CODE,
};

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
    /// Rate limiting configuration
    rate_limit: RateLimitConfig,
}

impl HttpServer {
    /// Create a new HTTP server.
    pub fn new(config: &MintConfig, mint: Arc<Mint>, quote_manager: Arc<QuoteManager>, rate_limit: RateLimitConfig) -> Self {
        let addr: SocketAddr = format!("{}:{}", config.listen_host, config.listen_port)
            .parse()
            .expect("Invalid listen address");

        Self {
            addr,
            mint,
            quote_manager,
            keyset_manager: None,
            bolt12_state: None,
            rate_limit,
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
                .with_state(keyset_state)
        });

        // Create BOLT12 router if state is provided
        let bolt12_router: Option<Router> = self.bolt12_state.map(|state| {
            Router::new()
                .route("/v1/info/bolt12-offer", get(bolt12::get_bolt12_offer))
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
        // Rate limiting: global RPM per IP
        let governor_config = GovernorConfigBuilder::default()
            .per_second(self.rate_limit.global_rpm as u64 / 60)
            .burst_size(self.rate_limit.global_rpm)
            .key_extractor(SmartIpKeyExtractor)
            .finish()
            .expect("Failed to build rate limit config");

        let app = app
            .layer(GovernorLayer { config: Arc::new(governor_config) })
            .layer(RequestBodyLimitLayer::new(self.rate_limit.body_limit_bytes))
            .layer(TraceLayer::new_for_http())
            .layer(CompressionLayer::new());

        // Create TCP listener
        let listener = TcpListener::bind(self.addr)
            .await
            .map_err(|e| Error::Http(format!("Failed to bind HTTP server: {}", e)))?;

        info!("HTTP server listening on {}", self.addr);

        // Serve
        axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use axum::routing::get;
    use tower_governor::GovernorLayer;
    use tower_governor::governor::GovernorConfigBuilder;
    use tower_governor::key_extractor::SmartIpKeyExtractor;

    async fn ok_handler() -> StatusCode {
        StatusCode::OK
    }

    #[tokio::test]
    async fn test_rate_limit_returns_429() {
        // Create a minimal app with a very low rate limit (2 req/sec, burst 2)
        let governor_config = GovernorConfigBuilder::default()
            .per_second(2)
            .burst_size(2)
            .key_extractor(SmartIpKeyExtractor)
            .finish()
            .unwrap();

        let app = Router::new()
            .route("/test", get(ok_handler))
            .layer(GovernorLayer { config: Arc::new(governor_config) });

        // Bind to random port
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        tokio::spawn(async move {
            axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
                .await
                .unwrap();
        });

        let client = reqwest::Client::new();
        let url = format!("http://{}/test", addr);

        // First 2 requests should succeed (burst size)
        let r1 = client.get(&url).send().await.unwrap();
        assert_eq!(r1.status(), 200);
        let r2 = client.get(&url).send().await.unwrap();
        assert_eq!(r2.status(), 200);

        // Third request should be rate limited (429)
        let r3 = client.get(&url).send().await.unwrap();
        assert_eq!(r3.status(), 429);
    }

    #[tokio::test]
    async fn test_body_limit_returns_413() {
        let app = Router::new()
            .route("/test", axum::routing::post(ok_handler))
            .layer(RequestBodyLimitLayer::new(100)); // 100 bytes max

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        tokio::spawn(async move {
            axum::serve(listener, app.into_make_service())
                .await
                .unwrap();
        });

        let client = reqwest::Client::new();
        let url = format!("http://{}/test", addr);

        // Small body should work
        let r1 = client.post(&url).body("small").send().await.unwrap();
        assert_eq!(r1.status(), 200);

        // Large body should be rejected
        let big_body = "x".repeat(200);
        let r2 = client.post(&url).body(big_body).send().await.unwrap();
        assert_eq!(r2.status().as_u16(), 413);
    }
}
