//! ehash-cli library - reusable components for ehash wallet and mint interaction.
//!
//! This library provides:
//! - `wallet`: Keypair management and Schnorr signing
//! - `client`: HTTP client for mint API (NUT-28)
//! - `config`: Configuration file management

pub mod client;
pub mod config;
pub mod wallet;

pub use client::{MintClient, Quote, QuoteLookupRequest, QuoteLookupResponse, QuoteState};
pub use wallet::Wallet;
