//! ehash-core: Core logic integrating Stratum V2 and CDK for ehash
//!
//! This crate provides the `EhashPubkey` type for the Ehash extension (0x0003),
//! which enables associating mining activity with a specific identity via
//! a 33-byte compressed secp256k1 public key.

pub mod error;
pub mod pubkey;
pub mod tlv;

pub use error::EhashPubkeyError;
pub use pubkey::{
    EhashPubkey, EHASH_PUBKEY_LENGTH, EXTENSION_TYPE_EHASH, TLV_FIELD_TYPE_EHASH_PUBKEY,
};
pub use tlv::ehash_pubkey_from_tlv;

pub fn init() {
    tracing::info!("ehash-core initialized");
}
