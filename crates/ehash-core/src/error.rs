//! Error types for ehash-core.

use std::fmt;

/// Errors specific to the Ehash extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EhashPubkeyError {
    /// EhashPubkey has incorrect length (must be exactly 33 bytes).
    ///
    /// Contains the actual length in bytes.
    InvalidLength(usize),

    /// Extension type in TLV does not match expected value (0x0003).
    ///
    /// Contains the actual extension_type found.
    InvalidExtensionType(u16),

    /// Field type in TLV does not match expected value (0x01).
    ///
    /// Contains the actual field_type found.
    InvalidFieldType(u8),

    /// Invalid pubkey format (bad prefix or invalid format).
    InvalidPubkey(String),

    /// Invalid bech32 encoding.
    InvalidBech32(String),

    /// Wrong human-readable part (HRP) in bech32 string.
    /// Expected "hpub", got something else.
    WrongHrp(String),
}

impl fmt::Display for EhashPubkeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EhashPubkeyError::InvalidLength(len) => write!(
                f,
                "EhashPubkey length {} bytes, expected exactly 33 bytes",
                len
            ),
            EhashPubkeyError::InvalidExtensionType(ext_type) => write!(
                f,
                "Invalid extension type 0x{:04x}, expected 0x0003 (Ehash)",
                ext_type
            ),
            EhashPubkeyError::InvalidFieldType(field_type) => write!(
                f,
                "Invalid field type 0x{:02x}, expected 0x01 (EhashPubkey)",
                field_type
            ),
            EhashPubkeyError::InvalidPubkey(msg) => write!(f, "Invalid pubkey: {}", msg),
            EhashPubkeyError::InvalidBech32(msg) => write!(f, "Invalid bech32 encoding: {}", msg),
            EhashPubkeyError::WrongHrp(hrp) => {
                write!(f, "Wrong HRP '{}', expected 'hpub'", hrp)
            }
        }
    }
}

impl std::error::Error for EhashPubkeyError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ehash_pubkey_error_display() {
        let err = EhashPubkeyError::InvalidLength(32);
        assert!(err.to_string().contains("32"));
        assert!(err.to_string().contains("33"));

        let err = EhashPubkeyError::InvalidExtensionType(0x0099);
        assert!(err.to_string().contains("0x0099"));
        assert!(err.to_string().contains("0x0003"));

        let err = EhashPubkeyError::InvalidFieldType(0x05);
        assert!(err.to_string().contains("0x05"));
        assert!(err.to_string().contains("0x01"));

        let err = EhashPubkeyError::InvalidPubkey("bad prefix".to_string());
        assert!(err.to_string().contains("bad prefix"));
    }
}
