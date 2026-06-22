//! Trait abstraction over the mint transport layer.
//!
//! Allows the wallet task to communicate with the mint via HTTP (existing)
//! or Iroh (future P2P transport) without changing business logic.

use async_trait::async_trait;

use ehash_cli::client::Quote;
use ehash_cli::melt::{KeysetLifecycleInfo, TrancheConfigResponse};
use ehash_cli::wallet::Wallet;
use ehash_cli::{MintClient, QuoteState};

/// Trait abstracting mint API transport (HTTP, Iroh, mock, etc.).
#[async_trait]
pub trait MintTransportClient: Send + Sync {
    /// Fetch keyset lifecycle info from the mint.
    async fn get_keysets_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>, String>;

    /// Fetch tranche configuration from the mint.
    async fn get_tranches(&self) -> Result<TrancheConfigResponse, String>;

    /// Query quotes by wallet pubkey with optional unit and state filter.
    async fn query_quotes_by_pubkey(
        &self,
        wallet: &Wallet,
        unit: Option<&str>,
        state: QuoteState,
    ) -> Result<Vec<Quote>, String>;
}

// ---------------------------------------------------------------------------
// HTTP implementation (wraps existing MintClient)
// ---------------------------------------------------------------------------

/// HTTP-based mint transport using the existing `MintClient` from ehash-cli.
pub struct HttpMintTransport {
    client: MintClient,
}

impl HttpMintTransport {
    /// Create a new HTTP transport pointing at the given mint URL.
    pub fn new(mint_url: &str) -> Self {
        Self {
            client: MintClient::new(mint_url),
        }
    }

    /// Access the underlying `MintClient` for operations not yet on the trait.
    pub fn inner(&self) -> &MintClient {
        &self.client
    }
}

#[async_trait]
impl MintTransportClient for HttpMintTransport {
    async fn get_keysets_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>, String> {
        self.client
            .get_keysets_lifecycle()
            .await
            .map_err(|e| e.to_string())
    }

    async fn get_tranches(&self) -> Result<TrancheConfigResponse, String> {
        self.client.get_tranches().await.map_err(|e| e.to_string())
    }

    async fn query_quotes_by_pubkey(
        &self,
        wallet: &Wallet,
        unit: Option<&str>,
        state: QuoteState,
    ) -> Result<Vec<Quote>, String> {
        self.client
            .query_quotes_by_pubkey(wallet, unit, state)
            .await
            .map_err(|e| e.to_string())
    }
}

// ---------------------------------------------------------------------------
// Iroh (P2P) placeholder implementation
// ---------------------------------------------------------------------------

/// Placeholder for future Iroh-based P2P mint transport.
pub struct IrohMintTransport;

impl IrohMintTransport {
    /// Create a new Iroh transport (not yet functional).
    #[allow(dead_code)]
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl MintTransportClient for IrohMintTransport {
    async fn get_keysets_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>, String> {
        Err("Iroh transport not yet implemented".to_string())
    }

    async fn get_tranches(&self) -> Result<TrancheConfigResponse, String> {
        Err("Iroh transport not yet implemented".to_string())
    }

    async fn query_quotes_by_pubkey(
        &self,
        _wallet: &Wallet,
        _unit: Option<&str>,
        _state: QuoteState,
    ) -> Result<Vec<Quote>, String> {
        Err("Iroh transport not yet implemented".to_string())
    }
}
