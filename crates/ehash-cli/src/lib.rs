//! ehash-cli library - reusable components for ehash wallet and mint interaction.
//!
//! This library provides:
//! - `wallet`: Keypair management and Schnorr signing
//! - `client`: HTTP client for mint API (NUT-28)
//! - `config`: Configuration file management
//! - `mint`: Token minting/redemption from paid quotes
//! - `melt`: Token melting to convert ehash to sats
//! - `send`: Create Cashu tokens for transfer
//! - `receive`: Import and swap Cashu tokens
//! - `store_io`: Crash-safe writes and locks for wallet files
//! - `journal`: Write-ahead journal of outputs sent to the mint
//! - `units`: Tranche units and the keyset-to-unit map

pub mod client;
pub mod config;
pub mod journal;
pub mod melt;
pub mod mint;
pub mod receive;
pub mod send;
pub mod store_io;
pub mod units;
pub mod wallet;

pub use client::{MintClient, Quote, QuoteLookupRequest, QuoteLookupResponse, QuoteState};
pub use melt::{
    select_proofs_for_amount, stored_proof_to_melt, DisplayTrancheConfig, GlobalConfig,
    KeysetLifecycleInfo, MeltExecuteResponse, MeltInfo, MeltPreviewResponse, MeltQuoteResponse,
    ProofForMelt, TrancheConfigResponse, TrancheEntry,
};
pub use mint::{MintRedeemer, StoredProof, TokenStore};
pub use wallet::{
    load_wallet_checked, load_wallet_from, save_wallet_to, save_wallet_to_overwrite,
    wallet_exists_at, wallet_path, Wallet, WalletLoadError,
};
