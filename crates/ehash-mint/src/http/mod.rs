//! HTTP server for the Cashu API.
//!
//! This module provides the HTTP server that exposes the standard Cashu NUT
//! endpoints for token operations, plus the custom ehash payment method.

mod nut28;

use crate::config::MintConfig;
use crate::error::{Error, Result};
use crate::mint::QuoteManager;

use cdk::mint::Mint;
use cdk_axum::create_mint_router;
use tower_http::compression::CompressionLayer;
use tower_http::trace::TraceLayer;

use axum::routing::post;
use axum::Router;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::info;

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
        }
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

        // Merge the routers - CDK router first, then our custom routes
        let app = cdk_router
            .merge(nut28_router)
            .layer(TraceLayer::new_for_http())
            .layer(CompressionLayer::new());

        // Create TCP listener
        let listener = TcpListener::bind(self.addr)
            .await
            .map_err(|e| Error::Http(format!("Failed to bind HTTP server: {}", e)))?;

        info!("HTTP server listening on {}", self.addr);

        // Serve
        axum::serve(listener, app)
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
