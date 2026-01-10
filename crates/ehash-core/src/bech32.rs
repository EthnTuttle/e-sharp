//! Bech32 encoding utilities for ehash pubkeys.
//!
//! Provides "hpub" prefix bech32 encoding for EhashPubkey, similar to how
//! Bitcoin uses "bc" for mainnet addresses and Lightning uses "lnbc" for invoices.

use bech32::{Bech32m, Hrp};

use crate::error::EhashPubkeyError;
use crate::pubkey::{EhashPubkey, EHASH_PUBKEY_LENGTH};

/// Human-readable part for ehash pubkeys.
pub const HPUB_HRP: &str = "hpub";

/// Encodes an EhashPubkey as a bech32m string with "hpub" prefix.
///
/// # Example
///
/// ```ignore
/// let pubkey = EhashPubkey::new([0x02; 33])?;
/// let encoded = encode_hpub(&pubkey);
/// assert!(encoded.starts_with("hpub1"));
/// ```
pub fn encode_hpub(pubkey: &EhashPubkey) -> String {
    let hrp = Hrp::parse(HPUB_HRP).expect("hpub is a valid HRP");
    bech32::encode::<Bech32m>(hrp, pubkey.as_bytes()).expect("encoding should not fail")
}

/// Decodes a bech32m "hpub" string into an EhashPubkey.
///
/// # Errors
///
/// Returns an error if:
/// - The string is not valid bech32m
/// - The HRP is not "hpub" (case-insensitive)
/// - The decoded data is not exactly 33 bytes
/// - The pubkey prefix byte is invalid (not 0x02 or 0x03)
pub fn decode_hpub(s: &str) -> Result<EhashPubkey, EhashPubkeyError> {
    let (hrp, data) =
        bech32::decode(s).map_err(|e| EhashPubkeyError::InvalidBech32(e.to_string()))?;

    // bech32 is case-insensitive, so compare lowercase
    if hrp.as_str().to_lowercase() != HPUB_HRP {
        return Err(EhashPubkeyError::WrongHrp(hrp.to_string()));
    }

    if data.len() != EHASH_PUBKEY_LENGTH {
        return Err(EhashPubkeyError::InvalidLength(data.len()));
    }

    EhashPubkey::from_bytes(&data)
        .map_err(|e| EhashPubkeyError::InvalidPubkey(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test pubkey with 0x02 prefix
    const VALID_PUBKEY_02: [u8; 33] = [
        0x02, 0x79, 0xBE, 0x66, 0x7E, 0xF9, 0xDC, 0xBB, 0xAC, 0x55, 0xA0, 0x62, 0x95, 0xCE, 0x87,
        0x0B, 0x07, 0x02, 0x9B, 0xFC, 0xDB, 0x2D, 0xCE, 0x28, 0xD9, 0x59, 0xF2, 0x81, 0x5B, 0x16,
        0xF8, 0x17, 0x98,
    ];

    // Test pubkey with 0x03 prefix
    const VALID_PUBKEY_03: [u8; 33] = [
        0x03, 0x79, 0xBE, 0x66, 0x7E, 0xF9, 0xDC, 0xBB, 0xAC, 0x55, 0xA0, 0x62, 0x95, 0xCE, 0x87,
        0x0B, 0x07, 0x02, 0x9B, 0xFC, 0xDB, 0x2D, 0xCE, 0x28, 0xD9, 0x59, 0xF2, 0x81, 0x5B, 0x16,
        0xF8, 0x17, 0x98,
    ];

    #[test]
    fn test_encode_decode_roundtrip() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_02).unwrap();
        let encoded = encode_hpub(&pubkey);

        assert!(encoded.starts_with("hpub1"));

        let decoded = decode_hpub(&encoded).unwrap();
        assert_eq!(pubkey, decoded);
    }

    #[test]
    fn test_encode_decode_03_prefix() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_03).unwrap();
        let encoded = encode_hpub(&pubkey);
        let decoded = decode_hpub(&encoded).unwrap();
        assert_eq!(pubkey, decoded);
    }

    #[test]
    fn test_decode_wrong_hrp() {
        // Create a valid bech32 string but with wrong HRP
        let hrp = Hrp::parse("wrong").unwrap();
        let encoded = bech32::encode::<Bech32m>(hrp, &VALID_PUBKEY_02).unwrap();

        let result = decode_hpub(&encoded);
        assert!(matches!(result, Err(EhashPubkeyError::WrongHrp(_))));
    }

    #[test]
    fn test_decode_invalid_bech32() {
        let result = decode_hpub("not-valid-bech32!");
        assert!(matches!(result, Err(EhashPubkeyError::InvalidBech32(_))));
    }

    #[test]
    fn test_decode_wrong_length() {
        // Encode only 32 bytes instead of 33
        let hrp = Hrp::parse(HPUB_HRP).unwrap();
        let short_data = [0x02u8; 32];
        let encoded = bech32::encode::<Bech32m>(hrp, &short_data).unwrap();

        let result = decode_hpub(&encoded);
        assert!(matches!(result, Err(EhashPubkeyError::InvalidLength(32))));
    }

    #[test]
    fn test_decode_invalid_prefix() {
        // Valid 33 bytes but invalid prefix (0x04 = uncompressed)
        let hrp = Hrp::parse(HPUB_HRP).unwrap();
        let mut invalid_pubkey = VALID_PUBKEY_02;
        invalid_pubkey[0] = 0x04;
        let encoded = bech32::encode::<Bech32m>(hrp, &invalid_pubkey).unwrap();

        let result = decode_hpub(&encoded);
        assert!(matches!(result, Err(EhashPubkeyError::InvalidPubkey(_))));
    }

    #[test]
    fn test_case_insensitive() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_02).unwrap();
        let encoded = encode_hpub(&pubkey);

        // bech32 is case-insensitive
        let upper = encoded.to_uppercase();
        let decoded = decode_hpub(&upper).unwrap();
        assert_eq!(pubkey, decoded);
    }
}
