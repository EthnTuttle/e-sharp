//! ehash-core: Core logic integrating Stratum V2 and CDK for ehash
//!
//! This crate provides the `EhashPubkey` type for the Ehash extension (0x0003),
//! which enables associating mining activity with a specific identity via
//! a 33-byte compressed secp256k1 public key.
//!
//! # Features
//!
//! - `EhashPubkey`: 33-byte compressed secp256k1 public key with validation
//! - Bech32 "hpub" encoding/decoding for human-readable pubkey format
//! - Username parsing to extract hpub from SV2 user identity field
//! - TLV encoding for SV2 extension messages

pub mod bech32;
pub mod error;
pub mod pubkey;
pub mod tlv;
pub mod username;

pub use bech32::HPUB_HRP;
pub use error::EhashPubkeyError;
pub use pubkey::{
    EhashPubkey, EHASH_PUBKEY_LENGTH, EXTENSION_TYPE_EHASH, TLV_FIELD_TYPE_EHASH_PUBKEY,
};
pub use tlv::ehash_pubkey_from_tlv;
pub use username::{extract_worker_suffix, parse_hpub_from_username};

pub fn init() {
    tracing::info!("ehash-core initialized");
}
