//! ehash-translator: SV1 to SV2 translator with ehash extension support.
//!
//! This crate wraps the standard SV2 translator (translator_sv2) and adds
//! support for the ehash extension (0x0003). It enables miners to associate
//! their mining activity with a specific identity via bech32-encoded "hpub"
//! pubkeys.
//!
//! # Features
//!
//! - Parses hpub from miner usernames (e.g., "hpub1q...worker1")
//! - Falls back to configurable default pubkey
//! - Injects ehash TLV into OpenExtendedMiningChannel messages
//! - Full compatibility with standard SV2 pools that support ehash extension
//!
//! # Example Configuration
//!
//! ```toml
//! [ehash]
//! default_hpub = "hpub1qy79be667ef9dcbbac55a..."
//!
//! [[upstreams]]
//! address = "pool.example.com"
//! port = 34255
//! authority_pubkey = "9bDuixKmZqAJnrmP746n8zU1..."
//!
//! downstream_address = "0.0.0.0"
//! downstream_port = 3333
//! aggregate_channels = true
//! ```

pub mod config;
pub mod provider;

pub use config::{EhashConfig, EhashTranslatorConfig, UpstreamConfig};
pub use provider::EhashTlvProvider;

// Re-export translator_sv2 for convenience
pub use translator_sv2;

/// Initialize the ehash-translator library.
pub fn init() {
    tracing::info!("ehash-translator initialized");
}
