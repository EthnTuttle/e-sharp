//! ehash-jdc: Ehash-enabled Job Declarator Client.
//!
//! This crate wraps the standard JDC (jd_client_sv2) with ehash support.
//! Miners include their ehash pubkey in their username using the bech32 "hpub" format.
//!
//! # How it works
//!
//! 1. Translator connects with miner's username as `user_identity` (e.g., "hpub1q...worker1")
//! 2. JDC stores `user_identity` in each channel
//! 3. When processing shares, the hpub can be extracted from the channel's `user_identity`
//! 4. The pubkey is used for ehash minting (see Phase 3 in ROADMAP.md)
//!
//! # Example Configuration
//!
//! ```toml
//! listen_address = "0.0.0.0"
//! listen_port = 34265
//!
//! [ehash]
//! require_ehash_downstream = false
//!
//! [[upstreams]]
//! pool_address = "pool.example.com"
//! pool_port = 34255
//! jds_address = "jds.example.com"
//! jds_port = 34265
//! authority_pubkey = "9bDuixKmZqAJnrmP746n8zU1..."
//! ```

pub mod config;
pub mod pubkey_store;

pub use config::{EhashJdcConfig, EhashJdcFullConfig, TemplateProviderConfig, UpstreamConfig};
pub use pubkey_store::EhashPubkeyStore;

// Re-export jd_client_sv2 for convenience
pub use jd_client_sv2;

/// Initialize the ehash-jdc library.
pub fn init() {
    tracing::info!("ehash-jdc initialized");
}
