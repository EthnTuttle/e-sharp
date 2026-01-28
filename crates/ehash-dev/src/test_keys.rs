//! Hardcoded test keys for development environment.
//!
//! These keys are from the sv2-apps example configurations and are
//! safe to use for local development and testing. DO NOT use these
//! keys in production.

/// Test authority public key (base58-encoded secp256k1 with version prefix).
/// Used for noise protocol encryption in SV2 connections.
/// This is the standard format used by pool_sv2, jd_server, and jd_client.
pub const TEST_AUTHORITY_PUBLIC_KEY: &str = "9auqWEzQDVyd2oe1JVGFLMLHZtCo2FFqZwtKA5gd9xbuEu7PH72";

/// Test authority secret key (base58-encoded secp256k1).
/// Used for noise protocol encryption in SV2 connections.
pub const TEST_AUTHORITY_SECRET_KEY: &str = "mkDLTBBRxdBv998612qipDYoTK3YUrqLe8uWw7gu3iXbSrn2n";

/// Test regtest coinbase address (P2WPKH).
/// This is a well-known test address for regtest.
pub const TEST_COINBASE_ADDRESS: &str = "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080";

/// Test ehash pubkey (bech32m encoded with "hpub" HRP).
/// This is the generator point G encoded as a compressed pubkey.
///
/// DEPRECATED: The dev environment now creates a deterministic wallet instead.
/// This constant is kept only for unit tests.
#[allow(dead_code)]
pub const TEST_EHASH_HPUB: &str =
    "hpub1qfumuen7l8wthtz45p3ftn58pvrs9xlumvkuu2xet8egzkcklqtes9s6pqw";

/// Decodes a base58check-encoded secret key to raw 32 bytes.
pub fn decode_secret_key(encoded: &str) -> [u8; 32] {
    let decoded = bs58::decode(encoded)
        .with_check(None)
        .into_vec()
        .expect("Invalid base58check secret key");
    decoded
        .try_into()
        .expect("Secret key must be exactly 32 bytes")
}

/// Decodes a base58check-encoded public key (with 2-byte version prefix) to raw 32 bytes.
pub fn decode_public_key(encoded: &str) -> [u8; 32] {
    let decoded = bs58::decode(encoded)
        .with_check(None)
        .into_vec()
        .expect("Invalid base58check public key");
    // First 2 bytes are version prefix (0x01 0x00 for version 1)
    assert!(decoded.len() >= 34, "Public key too short");
    let key_bytes: [u8; 32] = decoded[2..34]
        .try_into()
        .expect("Public key must have 32 bytes after version");
    key_bytes
}

/// Get the test authority secret key as hex string (for ehash-mint config).
pub fn test_authority_secret_key_hex() -> String {
    hex::encode(decode_secret_key(TEST_AUTHORITY_SECRET_KEY))
}

/// Get the test authority public key as hex string (for ehash-mint config).
pub fn test_authority_public_key_hex() -> String {
    hex::encode(decode_public_key(TEST_AUTHORITY_PUBLIC_KEY))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_secret_key() {
        let secret = decode_secret_key(TEST_AUTHORITY_SECRET_KEY);
        assert_eq!(secret.len(), 32);
        // Verify it's not all zeros
        assert!(secret.iter().any(|&b| b != 0));
        println!("Secret key hex: {}", hex::encode(&secret));
    }

    #[test]
    fn test_decode_public_key() {
        let public = decode_public_key(TEST_AUTHORITY_PUBLIC_KEY);
        assert_eq!(public.len(), 32);
        // Verify it's not all zeros
        assert!(public.iter().any(|&b| b != 0));
        println!("Public key hex: {}", hex::encode(&public));
    }

    #[test]
    fn test_hex_helpers() {
        let secret_hex = test_authority_secret_key_hex();
        let public_hex = test_authority_public_key_hex();

        assert_eq!(secret_hex.len(), 64); // 32 bytes = 64 hex chars
        assert_eq!(public_hex.len(), 64);

        println!("Test authority secret key (hex): {}", secret_hex);
        println!("Test authority public key (hex): {}", public_hex);
    }
}
