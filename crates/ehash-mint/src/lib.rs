//! Ehash Mint - Issues ecash tokens for mining shares.
//!
//! This crate provides a daemon that:
//! 1. Listens for Sv2 connections from JDC using Noise protocol
//! 2. Receives EhashShareReport messages containing mining share data
//! 3. Creates pre-paid ecash quotes for each valid share
//! 4. Serves Cashu HTTP API for token redemption (including NUT-28 quote discovery)
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────┐
//! │                       ehash-mint                            │
//! │                                                             │
//! │  ┌─────────────┐    ┌──────────────┐    ┌───────────────┐  │
//! │  │ Sv2Listener │───>│ QuoteManager │───>│ CDK Mint      │  │
//! │  │ (Noise TCP) │    │ (amount calc)│    │ (ecash ops)   │  │
//! │  └─────────────┘    └──────────────┘    └───────────────┘  │
//! │        ^                                       │            │
//! │        │                                       v            │
//! │        │                              ┌───────────────┐     │
//! │  JDC connections                      │ HTTP API      │     │
//! │  (ShareReport)                        │ (Cashu+NUT28) │     │
//! │                                       └───────────────┘     │
//! └─────────────────────────────────────────────────────────────┘
//! ```
//!
//! # Token Amount Formula
//!
//! ```text
//! amount = (share_difficulty / network_difficulty) * base_reward * multiplier
//! ```
//!
//! Where `multiplier` is `block_bonus_multiplier` if a block was found, otherwise 1.
//! Minimum amount is always 1 ehash per valid share.
//!
//! # Example Configuration
//!
//! ```toml
//! [sv2]
//! listen_host = "0.0.0.0"
//! listen_port = 34266
//! authority_public_key = "..."
//! authority_secret_key = "..."
//!
//! [mint]
//! listen_host = "127.0.0.1"
//! listen_port = 8092
//! base_reward = 1000000
//! block_bonus_multiplier = 100
//! quote_expiry_secs = 86400
//!
//! [database]
//! type = "sqlite"
//! path = "./ehash-mint.db"
//! ```

pub mod cli;
pub mod config;
pub mod error;
pub mod http;
pub mod keyset;
pub mod mint;
pub mod sv2;

pub use cli::CliArgs;
pub use config::Settings;
pub use error::{Error, Result};
pub use http::{
    HttpServer, PostMintQuotesByPubkeyRequest, PostMintQuotesByPubkeyResponse,
    INVALID_SIGNATURE_ERROR_CODE,
};
pub use keyset::{
    KeysetLifecycle, KeysetLifecycleConfig, KeysetLifecycleManager, KeysetState, KeysetStore,
    PayoutTrigger,
};
pub use mint::{calculate_ehash_amount, EhashCdkMint, QuoteManager, QuoteRecord, EHASH_PAYMENT_METHOD, ehash_unit};
pub use sv2::{BlockFoundEvent, NoiseSv2Listener, ShareReport, Sv2Listener};

use std::sync::Arc;
use tracing::{error, info, warn};

/// The main ehash-mint daemon.
pub struct EhashMintDaemon {
    /// Configuration settings
    settings: Settings,
    /// Quote manager for processing shares
    quote_manager: Arc<QuoteManager>,
    /// Noise Sv2 listener (production, encrypted)
    noise_listener: Arc<NoiseSv2Listener>,
}

impl EhashMintDaemon {
    /// Create a new daemon with the given settings.
    ///
    /// # Panics
    /// Panics if the authority keys in the config are invalid.
    pub fn new(settings: Settings) -> Self {
        let quote_manager = Arc::new(QuoteManager::new(settings.mint.clone()));
        
        // Parse authority keys from config
        let authority_public_key = settings
            .sv2
            .authority_public_key_bytes()
            .expect("Invalid authority public key in config");
        let authority_secret_key = settings
            .sv2
            .authority_secret_key_bytes()
            .expect("Invalid authority secret key in config");
        
        let noise_listener = Arc::new(NoiseSv2Listener::new(
            settings.sv2.clone(),
            authority_public_key,
            authority_secret_key,
        ));

        Self {
            settings,
            quote_manager,
            noise_listener,
        }
    }

    /// Run the daemon.
    ///
    /// This starts the Sv2 listener, HTTP server, and share processing loop.
    /// Returns when shutdown is signaled or a fatal error occurs.
    pub async fn run(self) -> Result<()> {
        info!("Starting ehash-mint daemon");
        info!("Sv2 listener: {}:{}", self.settings.sv2.listen_host, self.settings.sv2.listen_port);
        info!("HTTP API: {}:{}", self.settings.mint.listen_host, self.settings.mint.listen_port);
        info!("Database: {:?}", self.settings.database.path);
        info!("Base reward: {} ehash", self.settings.mint.base_reward);
        info!("Block bonus: {}x", self.settings.mint.block_bonus_multiplier);

        // Initialize CDK mint for HTTP API and share processing
        // Use a deterministic seed derived from the authority secret key for now
        // TODO: Make seed configurable or use proper key derivation
        let seed = self.settings.sv2.authority_secret_key_bytes()
            .expect("Already validated in new()");
        
        let cdk_mint = Arc::new(EhashCdkMint::new(
            self.settings.mint.clone(),
            self.settings.database.path.clone(),
            seed,
        ).await?);
        
        info!("CDK mint initialized: {}", cdk_mint.info().0);

        // Connect the CDK mint to the QuoteManager for share processing
        self.quote_manager.set_cdk_mint(Arc::clone(&cdk_mint)).await;

        // Create channel for share reports
        let (share_tx, share_rx) = async_channel::bounded(1000);

        // Start the HTTP server
        let http_server = HttpServer::new(
            &self.settings.mint,
            Arc::clone(cdk_mint.mint()),
            Arc::clone(&self.quote_manager),
        );
        let http_handle = tokio::spawn(async move {
            if let Err(e) = http_server.run().await {
                error!("HTTP server error: {}", e);
            }
        });

        // Start the Noise Sv2 listener
        // TODO: Pass block_found_tx and chain_tip_tx when keyset lifecycle manager is integrated
        let listener = self.noise_listener.clone();
        let listener_handle = tokio::spawn(async move {
            if let Err(e) = listener.run(share_tx, None, None).await {
                error!("Noise Sv2 listener error: {}", e);
            }
        });

        // Start the share processing loop
        let quote_manager = self.quote_manager.clone();
        let processor_handle = tokio::spawn(async move {
            Self::process_shares(share_rx, quote_manager).await;
        });

        // Start periodic cleanup task
        let cleanup_manager = self.quote_manager.clone();
        let cleanup_handle = tokio::spawn(async move {
            let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(300));
            loop {
                interval.tick().await;
                cleanup_manager.cleanup_expired().await;
                let stats = cleanup_manager.get_stats().await;
                info!("Quote manager stats: {}", stats);
            }
        });

        // Wait for shutdown signal
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("Received shutdown signal");
            }
            _ = http_handle => {
                warn!("HTTP server stopped unexpectedly");
            }
            _ = listener_handle => {
                warn!("Sv2 listener stopped unexpectedly");
            }
            _ = processor_handle => {
                warn!("Share processor stopped unexpectedly");
            }
        }

        // Shutdown
        self.noise_listener.shutdown();
        cleanup_handle.abort();

        info!("ehash-mint daemon stopped");
        Ok(())
    }

    /// Process incoming share reports.
    async fn process_shares(
        share_rx: async_channel::Receiver<sv2::listener::ShareReportEvent>,
        quote_manager: Arc<QuoteManager>,
    ) {
        info!("Share processor started");

        while let Ok(event) = share_rx.recv().await {
            match quote_manager.process_share(&event.report).await {
                Ok(record) => {
                    info!(
                        connection_id = event.connection_id,
                        quote_id = %record.quote_id,
                        amount = record.amount,
                        block_found = record.block_found,
                        "Created quote for share"
                    );
                }
                Err(Error::DuplicateShare(hash)) => {
                    warn!(
                        connection_id = event.connection_id,
                        share_hash = %hash,
                        "Duplicate share rejected"
                    );
                }
                Err(e) => {
                    error!(
                        connection_id = event.connection_id,
                        error = %e,
                        "Failed to process share"
                    );
                }
            }
        }

        info!("Share processor stopped");
    }

    /// Get the quote manager for external access.
    pub fn quote_manager(&self) -> &Arc<QuoteManager> {
        &self.quote_manager
    }

    /// Get the Noise Sv2 listener for external access.
    pub fn noise_listener(&self) -> &Arc<NoiseSv2Listener> {
        &self.noise_listener
    }
}
