//! Ehash Extension (extension_type=0x0003)
//!
//! This extension enables ehash mining by allowing miners to specify
//! a 33-byte secp256k1 compressed public key for associating mining activity
//! with a specific identity.

use std::fmt;

/// Extension type for Ehash
pub const EXTENSION_TYPE_EHASH: u16 = 0x0003;

/// TLV field type for ehash pubkey within this extension
pub const TLV_FIELD_TYPE_EHASH_PUBKEY: u8 = 0x01;

/// Length of a compressed secp256k1 public key in bytes
pub const EHASH_PUBKEY_LENGTH: usize = 33;

/// EhashPubkey for the Ehash extension.
///
/// This structure represents a 33-byte compressed secp256k1 public key that can be
/// appended to channel setup/update messages via TLV encoding when the Ehash
/// extension (0x0003) is negotiated.
///
/// The pubkey is used to associate mining activity (shares) with a specific identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EhashPubkey {
    /// Compressed secp256k1 public key (33 bytes)
    pub(crate) pubkey: [u8; EHASH_PUBKEY_LENGTH],
}

impl EhashPubkey {
    /// Creates a new EhashPubkey from a 33-byte array.
    ///
    /// # Errors
    ///
    /// Returns an error if the prefix byte is not `0x02` or `0x03`.
    pub fn new(pubkey: [u8; EHASH_PUBKEY_LENGTH]) -> Result<Self, &'static str> {
        Self::validate_prefix(pubkey[0])?;
        Ok(Self { pubkey })
    }

    /// Creates an EhashPubkey from a byte slice.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The slice length is not exactly 33 bytes
    /// - The prefix byte is not `0x02` or `0x03`
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() != EHASH_PUBKEY_LENGTH {
            return Err("EhashPubkey must be exactly 33 bytes");
        }
        Self::validate_prefix(bytes[0])?;
        let mut pubkey = [0u8; EHASH_PUBKEY_LENGTH];
        pubkey.copy_from_slice(bytes);
        Ok(Self { pubkey })
    }

    /// Validates the compressed pubkey prefix byte.
    ///
    /// A valid compressed secp256k1 public key must start with `0x02` or `0x03`.
    fn validate_prefix(prefix: u8) -> Result<(), &'static str> {
        match prefix {
            0x02 | 0x03 => Ok(()),
            _ => Err("Invalid compressed pubkey prefix (must be 0x02 or 0x03)"),
        }
    }

    /// Returns the public key as a byte slice.
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.pubkey
    }

    /// Returns the public key as a fixed-size array.
    #[inline]
    pub fn as_array(&self) -> &[u8; EHASH_PUBKEY_LENGTH] {
        &self.pubkey
    }

    /// Returns the hex representation of the public key.
    pub fn to_hex(&self) -> String {
        let mut hex = String::with_capacity(66);
        for byte in &self.pubkey {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{:02x}", byte);
        }
        hex
    }

    /// Creates an EhashPubkey from a hex string.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The hex string length is not 66 characters (33 bytes)
    /// - The hex string contains invalid characters
    /// - The prefix byte is not `0x02` or `0x03`
    pub fn from_hex(hex: &str) -> Result<Self, &'static str> {
        if hex.len() != 66 {
            return Err("Hex string must be exactly 66 characters (33 bytes)");
        }

        let mut pubkey = [0u8; EHASH_PUBKEY_LENGTH];
        for (i, chunk) in hex.as_bytes().chunks(2).enumerate() {
            let byte_str = std::str::from_utf8(chunk).map_err(|_| "Invalid UTF-8 in hex string")?;
            pubkey[i] = u8::from_str_radix(byte_str, 16).map_err(|_| "Invalid hex character")?;
        }

        Self::new(pubkey)
    }

    /// Creates an EhashPubkey from a bech32-encoded "hpub" string.
    ///
    /// # Example
    ///
    /// ```ignore
    /// let pubkey = EhashPubkey::from_bech32("hpub1q...")?;
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - The string is not valid bech32
    /// - The HRP is not "hpub"
    /// - The decoded data is not exactly 33 bytes
    /// - The pubkey prefix byte is invalid
    pub fn from_bech32(s: &str) -> Result<Self, crate::error::EhashPubkeyError> {
        crate::bech32::decode_hpub(s)
    }

    /// Returns the bech32 "hpub" representation of the public key.
    ///
    /// # Example
    ///
    /// ```ignore
    /// let pubkey = EhashPubkey::new([0x02; 33])?;
    /// let bech32 = pubkey.to_bech32();
    /// assert!(bech32.starts_with("hpub1"));
    /// ```
    pub fn to_bech32(&self) -> String {
        crate::bech32::encode_hpub(self)
    }
}

impl fmt::Display for EhashPubkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "EhashPubkey({})", self.to_hex())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test pubkey with 0x02 prefix (even y-coordinate)
    const VALID_PUBKEY_02: [u8; 33] = [
        0x02, 0x79, 0xBE, 0x66, 0x7E, 0xF9, 0xDC, 0xBB, 0xAC, 0x55, 0xA0, 0x62, 0x95, 0xCE, 0x87,
        0x0B, 0x07, 0x02, 0x9B, 0xFC, 0xDB, 0x2D, 0xCE, 0x28, 0xD9, 0x59, 0xF2, 0x81, 0x5B, 0x16,
        0xF8, 0x17, 0x98,
    ];

    // Test pubkey with 0x03 prefix (odd y-coordinate)
    const VALID_PUBKEY_03: [u8; 33] = [
        0x03, 0x79, 0xBE, 0x66, 0x7E, 0xF9, 0xDC, 0xBB, 0xAC, 0x55, 0xA0, 0x62, 0x95, 0xCE, 0x87,
        0x0B, 0x07, 0x02, 0x9B, 0xFC, 0xDB, 0x2D, 0xCE, 0x28, 0xD9, 0x59, 0xF2, 0x81, 0x5B, 0x16,
        0xF8, 0x17, 0x98,
    ];

    #[test]
    fn test_new_valid_pubkey_02() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_02).unwrap();
        assert_eq!(pubkey.as_bytes(), &VALID_PUBKEY_02);
    }

    #[test]
    fn test_new_valid_pubkey_03() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_03).unwrap();
        assert_eq!(pubkey.as_bytes(), &VALID_PUBKEY_03);
    }

    #[test]
    fn test_new_invalid_prefix() {
        let mut invalid = VALID_PUBKEY_02;
        invalid[0] = 0x04; // Uncompressed prefix
        let result = EhashPubkey::new(invalid);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("prefix"));
    }

    #[test]
    fn test_from_bytes_valid() {
        let pubkey = EhashPubkey::from_bytes(&VALID_PUBKEY_02).unwrap();
        assert_eq!(pubkey.as_bytes(), &VALID_PUBKEY_02);
    }

    #[test]
    fn test_from_bytes_wrong_length() {
        let short = [0x02; 32];
        let result = EhashPubkey::from_bytes(&short);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("33 bytes"));

        let long = [0x02; 34];
        let result = EhashPubkey::from_bytes(&long);
        assert!(result.is_err());
    }

    #[test]
    fn test_from_bytes_invalid_prefix() {
        let mut invalid = VALID_PUBKEY_02.to_vec();
        invalid[0] = 0x00;
        let result = EhashPubkey::from_bytes(&invalid);
        assert!(result.is_err());
    }

    #[test]
    fn test_to_hex() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_02).unwrap();
        let hex = pubkey.to_hex();
        assert_eq!(hex.len(), 66);
        assert!(hex.starts_with("02"));
    }

    #[test]
    fn test_from_hex_valid() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_02).unwrap();
        let hex = pubkey.to_hex();
        let restored = EhashPubkey::from_hex(&hex).unwrap();
        assert_eq!(pubkey, restored);
    }

    #[test]
    fn test_from_hex_invalid_length() {
        let result = EhashPubkey::from_hex("0279be66");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("66 characters"));
    }

    #[test]
    fn test_from_hex_invalid_chars() {
        let invalid_hex = "0279be66gg9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";
        let result = EhashPubkey::from_hex(invalid_hex);
        assert!(result.is_err());
    }

    #[test]
    fn test_display() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_02).unwrap();
        let display = format!("{}", pubkey);
        assert!(display.starts_with("EhashPubkey(02"));
        assert!(display.ends_with(")"));
    }

    #[test]
    fn test_as_array() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_02).unwrap();
        let array: &[u8; 33] = pubkey.as_array();
        assert_eq!(array, &VALID_PUBKEY_02);
    }

    #[test]
    fn test_clone_and_eq() {
        let pubkey1 = EhashPubkey::new(VALID_PUBKEY_02).unwrap();
        let pubkey2 = pubkey1.clone();
        assert_eq!(pubkey1, pubkey2);

        let pubkey3 = EhashPubkey::new(VALID_PUBKEY_03).unwrap();
        assert_ne!(pubkey1, pubkey3);
    }

    #[test]
    fn test_constants() {
        assert_eq!(EXTENSION_TYPE_EHASH, 0x0003);
        assert_eq!(TLV_FIELD_TYPE_EHASH_PUBKEY, 0x01);
        assert_eq!(EHASH_PUBKEY_LENGTH, 33);
    }

    #[test]
    fn test_bech32_roundtrip() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_02).unwrap();
        let bech32 = pubkey.to_bech32();
        assert!(bech32.starts_with("hpub1"));

        let restored = EhashPubkey::from_bech32(&bech32).unwrap();
        assert_eq!(pubkey, restored);
    }

    #[test]
    fn test_bech32_03_prefix() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_03).unwrap();
        let bech32 = pubkey.to_bech32();
        let restored = EhashPubkey::from_bech32(&bech32).unwrap();
        assert_eq!(pubkey, restored);
    }
}
