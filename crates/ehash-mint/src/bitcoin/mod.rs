//! Bitcoin RPC integration for ehash mint.
//!
//! This module provides a Bitcoin Core RPC client for:
//! - Tracking block confirmations
//! - Detecting orphaned blocks
//! - Querying coinbase values
//! - Reading the chain tip's height and nBits for difficulty-epoch separation

mod client;
mod config;

pub use client::{BitcoinNode, BitcoinRpcClient, BitcoinRpcError, BlockPosition, ChainTipInfo};
pub use config::BitcoinRpcConfig;
