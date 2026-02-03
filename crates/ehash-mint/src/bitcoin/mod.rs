//! Bitcoin RPC integration for ehash mint.
//!
//! This module provides a Bitcoin Core RPC client for:
//! - Tracking block confirmations
//! - Detecting orphaned blocks
//! - Querying coinbase values (future)

mod client;
mod config;

pub use client::{BitcoinRpcClient, BitcoinRpcError};
pub use config::BitcoinRpcConfig;
