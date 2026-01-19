//! ehash-translator: SV1 to SV2 translator with ehash pubkey support.
//!
//! This crate wraps the standard SV2 translator (translator_sv2) and adds
//! support for ehash mining. Miners include their ehash pubkey in their
//! username using the bech32 "hpub" format.
//!
//! # How it works
//!
//! 1. Miner connects with username like `hpub1q...worker1`
//! 2. Translator opens upstream channel with that username as `user_identity`
//! 3. Upstream JDC/Pool parses the hpub from `user_identity`
//!
//! # Key Configuration
//!
//! - `aggregate_channels = false` - Each miner gets their own upstream channel
//! - Miner's username flows through as `user_identity`
//!
//! # Example Configuration
//!
//! ```toml
//! [[upstreams]]
//! address = "pool.example.com"
//! port = 34255
//! authority_pubkey = "9bDuixKmZqAJnrmP746n8zU1..."
//!
//! downstream_address = "0.0.0.0"
//! downstream_port = 3333
//! aggregate_channels = false  # Required for ehash - each miner needs own channel
//! ```

pub mod config;

pub use config::{EhashTranslatorConfig, UpstreamConfig};

// Re-export translator_sv2 for convenience
pub use translator_sv2;

/// Initialize the ehash-translator library.
pub fn init() {
    tracing::info!("ehash-translator initialized");
}
