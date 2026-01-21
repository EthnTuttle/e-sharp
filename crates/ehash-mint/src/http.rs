//! HTTP server for the Cashu API.
//!
//! This module provides the HTTP server that exposes the standard Cashu NUT
//! endpoints for token operations, plus the custom ehash payment method.

use crate::config::MintConfig;
use crate::error::{Error, Result};

use cdk::mint::Mint;
use cdk_axum::create_mint_router;
use tower_http::compression::CompressionLayer;
use tower_http::trace::TraceLayer;

use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::info;

/// HTTP server for the Cashu mint API.
pub struct HttpServer {
    /// Listen address
    addr: SocketAddr,
    /// The CDK mint
    mint: Arc<Mint>,
}

impl HttpServer {
    /// Create a new HTTP server.
    pub fn new(config: &MintConfig, mint: Arc<Mint>) -> Self {
        let addr: SocketAddr = format!("{}:{}", config.listen_host, config.listen_port)
            .parse()
            .expect("Invalid listen address");

        Self { addr, mint }
    }

    /// Run the HTTP server.
    ///
    /// This starts the axum server and blocks until shutdown.
    pub async fn run(self) -> Result<()> {
        info!("Starting HTTP server at {}", self.addr);

        // Create the CDK mint router
        // The second parameter controls whether bolt12 routes are included
        let router = create_mint_router(Arc::clone(&self.mint), false)
            .await
            .map_err(|e| Error::Http(e.to_string()))?;

        // Add middleware
        let app = router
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
