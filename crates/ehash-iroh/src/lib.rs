//! Unified Iroh connectivity layer for ehash.
//!
//! This crate provides shared types, service traits, identity management,
//! admission policy, and endpoint/client wrappers for Iroh-based P2P
//! communication between ehash daemons and their clients.

pub mod admission;
pub mod alpn;
pub mod client;
pub mod config;
pub mod duplex;
pub mod endpoint;
pub mod identity;
pub mod services;
pub mod types;

// Re-export key public items at crate root for convenience.
pub use admission::AdmissionPolicy;
pub use alpn::{ALPN_EHASH_RPC_V1, ALPN_EHASH_SV2_V1};
pub use client::IrohClient;
pub use config::{IrohAdmissionConfig, IrohConfig};
pub use endpoint::IrohEndpoint;
pub use identity::{load_or_generate_key, EndpointId};
pub use duplex::{IrohDuplex, IrohReader, IrohWriter};
pub use services::{EhashJdcService, EhashMintService, EhashTranslatorService};
pub use types::*;

/// Re-export iroh connection/stream types needed by daemon accept loops.
pub mod conn {
    pub use iroh::endpoint::{Connection, Incoming, RecvStream, SendStream, VarInt};
    pub use iroh::{Endpoint, EndpointAddr};
}
