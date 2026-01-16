//! ehash-jdc: Ehash-enabled Job Declarator Client.
//!
//! This crate wraps the standard SV2 JD Client (jd_client_sv2) and adds
//! support for the ehash extension (0x0003). It tracks ehash pubkeys
//! associated with downstream mining channels.
//!
//! # Features
//!
//! - Extracts ehash pubkey from channel setup TLVs
//! - Stores channel_id -> EhashPubkey mappings
//! - Optionally requires ehash pubkey from downstream miners
//! - Full compatibility with standard SV2 pools
//!
//! # Configuration
//!
//! ```toml
//! [ehash]
//! require_ehash_downstream = false
//!
//! listen_address = "0.0.0.0"
//! listen_port = 34265
//!
//! [[upstreams]]
//! pool_address = "pool.example.com"
//! pool_port = 34255
//! jds_address = "jds.example.com"
//! jds_port = 34264
//! authority_pubkey = "..."
//! ```

pub mod config;
pub mod handler;
pub mod pubkey_store;

pub use config::{EhashJdcConfig, EhashJdcFullConfig, TemplateProviderConfig};
pub use handler::EhashTlvHandler;
pub use pubkey_store::EhashPubkeyStore;

// Re-export jd_client_sv2 for convenience
pub use jd_client_sv2;

/// Initialize the ehash-jdc library.
pub fn init() {
    tracing::info!("ehash-jdc initialized");
}
