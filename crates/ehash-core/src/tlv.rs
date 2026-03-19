//! TLV (Type-Length-Value) implementation for EhashPubkey.
//!
//! Implements the `TlvField` trait from parsers_sv2 for the `EhashPubkey` type.

use crate::pubkey::{
    EhashPubkey, EHASH_PUBKEY_LENGTH, EXTENSION_TYPE_EHASH, TLV_FIELD_TYPE_EHASH_PUBKEY,
};
use parsers_sv2::{ParserError, Tlv, TlvError, TlvField};

#[cfg(test)]
use crate::error::EhashPubkeyError;

impl TlvField for EhashPubkey {
    const EXTENSION_TYPE: u16 = EXTENSION_TYPE_EHASH;
    const FIELD_TYPE: u8 = TLV_FIELD_TYPE_EHASH_PUBKEY;

    /// Decodes a TLV from raw bytes.
    fn from_bytes(bytes: &[u8]) -> Result<Tlv, ParserError> {
        Tlv::decode(bytes).map_err(Into::into)
    }

    /// Encodes this EhashPubkey as raw TLV bytes.
    fn to_bytes(&self) -> Result<Vec<u8>, ParserError> {
        let tlv = self.to_tlv()?;
        tlv.encode().map_err(Into::into)
    }

    /// Creates an EhashPubkey from a parsed TLV.
    fn from_tlv(tlv: &Tlv) -> Result<Self, ParserError> {
        // Verify extension type
        if tlv.r#type.extension_type != Self::EXTENSION_TYPE {
            // Map to TlvError - extension type mismatch
            return Err(TlvError::BufferTooShort(
                tlv.r#type.extension_type as usize,
                Self::EXTENSION_TYPE as usize,
            )
            .into());
        }

        // Verify field type
        if tlv.r#type.field_type != Self::FIELD_TYPE {
            // Map to TlvError - field type mismatch
            return Err(TlvError::BufferTooShort(
                tlv.r#type.field_type as usize,
                Self::FIELD_TYPE as usize,
            )
            .into());
        }

        // Enforce exactly 33 bytes
        if tlv.value.len() != EHASH_PUBKEY_LENGTH {
            return Err(TlvError::BufferTooShort(tlv.value.len(), EHASH_PUBKEY_LENGTH).into());
        }

        // Create EhashPubkey from raw bytes
        EhashPubkey::from_bytes(&tlv.value).map_err(|_| {
            // Map pubkey validation error to TlvError
            TlvError::BufferTooShort(0, EHASH_PUBKEY_LENGTH).into()
        })
    }

    /// Converts this EhashPubkey into a TLV structure.
    fn to_tlv(&self) -> Result<Tlv, ParserError> {
        Ok(Tlv::new(
            Self::EXTENSION_TYPE,
            Self::FIELD_TYPE,
            self.as_bytes().to_vec(),
        ))
    }
}

/// Helper function to validate and create EhashPubkey from TLV with detailed errors.
///
/// This provides more detailed error information than the `TlvField` trait implementation,
/// which is constrained by the `ParserError` type.
#[cfg(test)]
fn ehash_pubkey_from_tlv(tlv: &Tlv) -> Result<EhashPubkey, EhashPubkeyError> {
    // Verify extension type
    if tlv.r#type.extension_type != EXTENSION_TYPE_EHASH {
        return Err(EhashPubkeyError::InvalidExtensionType(
            tlv.r#type.extension_type,
        ));
    }

    // Verify field type
    if tlv.r#type.field_type != TLV_FIELD_TYPE_EHASH_PUBKEY {
        return Err(EhashPubkeyError::InvalidFieldType(tlv.r#type.field_type));
    }

    // Enforce exactly 33 bytes
    if tlv.value.len() != EHASH_PUBKEY_LENGTH {
        return Err(EhashPubkeyError::InvalidLength(tlv.value.len()));
    }

    // Create EhashPubkey from raw bytes
    EhashPubkey::from_bytes(&tlv.value).map_err(|e| EhashPubkeyError::InvalidPubkey(e.to_string()))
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

    #[test]
    fn test_tlv_roundtrip() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_02).unwrap();

        // Convert to TLV
        let tlv = pubkey.to_tlv().unwrap();
        assert_eq!(tlv.r#type.extension_type, EXTENSION_TYPE_EHASH);
        assert_eq!(tlv.r#type.field_type, TLV_FIELD_TYPE_EHASH_PUBKEY);
        assert_eq!(tlv.value.len(), EHASH_PUBKEY_LENGTH);

        // Convert back from TLV
        let restored = EhashPubkey::from_tlv(&tlv).unwrap();
        assert_eq!(pubkey, restored);
    }

    #[test]
    fn test_tlv_bytes_roundtrip() {
        let pubkey = EhashPubkey::new(VALID_PUBKEY_02).unwrap();

        // Encode to bytes
        let bytes = pubkey.to_bytes().unwrap();

        // Decode TLV from bytes (TlvField::from_bytes returns a Tlv)
        let tlv = <EhashPubkey as TlvField>::from_bytes(&bytes).unwrap();

        // Convert TLV to pubkey
        let restored = EhashPubkey::from_tlv(&tlv).unwrap();
        assert_eq!(pubkey, restored);
    }

    #[test]
    fn test_helper_function_invalid_extension_type() {
        let tlv = Tlv::new(
            0x9999,
            TLV_FIELD_TYPE_EHASH_PUBKEY,
            VALID_PUBKEY_02.to_vec(),
        );
        let result = ehash_pubkey_from_tlv(&tlv);
        assert!(matches!(
            result,
            Err(EhashPubkeyError::InvalidExtensionType(0x9999))
        ));
    }

    #[test]
    fn test_helper_function_invalid_field_type() {
        let tlv = Tlv::new(EXTENSION_TYPE_EHASH, 0x99, VALID_PUBKEY_02.to_vec());
        let result = ehash_pubkey_from_tlv(&tlv);
        assert!(matches!(
            result,
            Err(EhashPubkeyError::InvalidFieldType(0x99))
        ));
    }

    #[test]
    fn test_helper_function_invalid_length() {
        let tlv = Tlv::new(
            EXTENSION_TYPE_EHASH,
            TLV_FIELD_TYPE_EHASH_PUBKEY,
            vec![0x02; 32], // Wrong length
        );
        let result = ehash_pubkey_from_tlv(&tlv);
        assert!(matches!(result, Err(EhashPubkeyError::InvalidLength(32))));
    }
}
