//! Hardcoded test keys for development environment.
//!
//! These keys are from the sv2-apps example configurations and are
//! safe to use for local development and testing. DO NOT use these
//! keys in production.

/// Test authority public key (base58-encoded secp256k1).
/// Used for noise protocol encryption in SV2 connections.
pub const TEST_AUTHORITY_PUBLIC_KEY: &str = "9auqWEzQDVyd2oe1JVGFLMLHZtCo2FFqZwtKA5gd9xbuEu7PH72";

/// Test authority secret key (base58-encoded secp256k1).
/// Used for noise protocol encryption in SV2 connections.
pub const TEST_AUTHORITY_SECRET_KEY: &str = "mkDLTBBRxdBv998612qipDYoTK3YUrqLe8uWw7gu3iXbSrn2n";

/// Test regtest coinbase address (P2WPKH).
/// This is a well-known test address for regtest.
pub const TEST_COINBASE_ADDRESS: &str = "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080";

/// Test ehash pubkey (bech32m encoded with "hpub" HRP).
/// This is the generator point G encoded as a compressed pubkey.
/// Used as a default hpub for miners that don't specify one.
pub const TEST_EHASH_HPUB: &str =
    "hpub1qfumuen7l8wthtz45p3ftn58pvrs9xlumvkuu2xet8egzkcklqtes9s6pqw";
