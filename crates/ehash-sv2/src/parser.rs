//! Ehash message parser and Sv2 protocol integration.
//!
//! This module provides the [`EhashMessage`] enum that wraps all ehash protocol
//! messages and implements the necessary traits for Sv2 framing and transmission.
//!
//! The implementation follows the pattern established by parsers-sv2, enabling
//! use with `NoiseTcpStream<EhashMessage>` for encrypted communication.

use core::convert::TryFrom;
use core::fmt;

use binary_sv2::{
    decodable::{DecodableField, FieldMarker},
    encodable::EncodableField,
    from_bytes, GetSize,
};
use framing_sv2::{framing::Sv2Frame, header::Header};
use parsers_sv2::IsSv2Message;

use crate::messages::{
    NetworkDifficultyUpdate, ShareReport, ShareReportAck, ShareReportError,
    CHANNEL_BIT_NETWORK_DIFFICULTY_UPDATE, CHANNEL_BIT_SHARE_REPORT, CHANNEL_BIT_SHARE_REPORT_ACK,
    CHANNEL_BIT_SHARE_REPORT_ERROR, EHASH_EXTENSION_TYPE, MSG_TYPE_NETWORK_DIFFICULTY_UPDATE,
    MSG_TYPE_SHARE_REPORT, MSG_TYPE_SHARE_REPORT_ACK, MSG_TYPE_SHARE_REPORT_ERROR,
};

/// Error type for ehash message parsing.
#[derive(Debug, Clone)]
pub enum EhashParserError {
    /// Unknown message type.
    UnexpectedMessage(u8),
    /// Binary deserialization error.
    BinarySv2(binary_sv2::Error),
    /// Frame too small for payload.
    BadPayloadSize,
    /// Wrong extension type (expected ehash extension).
    WrongExtensionType(u16),
}

impl fmt::Display for EhashParserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedMessage(t) => write!(f, "Unexpected ehash message type: 0x{:02x}", t),
            Self::BinarySv2(e) => write!(f, "Binary deserialization error: {:?}", e),
            Self::BadPayloadSize => write!(f, "Bad payload size"),
            Self::WrongExtensionType(t) => {
                write!(f, "Wrong extension type: 0x{:04x}, expected ehash", t)
            }
        }
    }
}

impl std::error::Error for EhashParserError {}

impl From<binary_sv2::Error> for EhashParserError {
    fn from(e: binary_sv2::Error) -> Self {
        Self::BinarySv2(e)
    }
}

/// Message type enum for parsing raw bytes into messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EhashMessageTypes {
    ShareReport = MSG_TYPE_SHARE_REPORT,
    ShareReportAck = MSG_TYPE_SHARE_REPORT_ACK,
    ShareReportError = MSG_TYPE_SHARE_REPORT_ERROR,
    NetworkDifficultyUpdate = MSG_TYPE_NETWORK_DIFFICULTY_UPDATE,
}

impl TryFrom<u8> for EhashMessageTypes {
    type Error = EhashParserError;

    fn try_from(v: u8) -> Result<Self, Self::Error> {
        match v {
            MSG_TYPE_SHARE_REPORT => Ok(Self::ShareReport),
            MSG_TYPE_SHARE_REPORT_ACK => Ok(Self::ShareReportAck),
            MSG_TYPE_SHARE_REPORT_ERROR => Ok(Self::ShareReportError),
            MSG_TYPE_NETWORK_DIFFICULTY_UPDATE => Ok(Self::NetworkDifficultyUpdate),
            _ => Err(EhashParserError::UnexpectedMessage(v)),
        }
    }
}

/// Ehash protocol messages (extension_type = EHASH_EXTENSION_TYPE).
///
/// This enum wraps all ehash-specific Sv2 messages and implements the
/// necessary traits for framing and transmission over NoiseTcpStream.
#[derive(Clone, Debug)]
pub enum EhashMessage<'a> {
    /// Share report from JDC to mint.
    ShareReport(ShareReport<'a>),
    /// Acknowledgment of successful share report.
    ShareReportAck(ShareReportAck),
    /// Error response for failed share report.
    ShareReportError(ShareReportError),
    /// Network difficulty update from JDC to mint.
    NetworkDifficultyUpdate(NetworkDifficultyUpdate),
}

impl fmt::Display for EhashMessage<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShareReport(m) => write!(f, "{}", m),
            Self::ShareReportAck(m) => write!(f, "{}", m),
            Self::ShareReportError(m) => write!(f, "{}", m),
            Self::NetworkDifficultyUpdate(m) => write!(f, "{}", m),
        }
    }
}

impl EhashMessage<'_> {
    /// Convert to static lifetime (owns all data).
    pub fn into_static(self) -> EhashMessage<'static> {
        match self {
            Self::ShareReport(m) => EhashMessage::ShareReport(m.into_static()),
            Self::ShareReportAck(m) => EhashMessage::ShareReportAck(m.into_static()),
            Self::ShareReportError(m) => EhashMessage::ShareReportError(m.into_static()),
            Self::NetworkDifficultyUpdate(m) => {
                EhashMessage::NetworkDifficultyUpdate(m.into_static())
            }
        }
    }
}

// ============================================================================
// IsSv2Message implementation
// ============================================================================

impl IsSv2Message for EhashMessage<'_> {
    fn message_type(&self) -> u8 {
        match self {
            Self::ShareReport(_) => MSG_TYPE_SHARE_REPORT,
            Self::ShareReportAck(_) => MSG_TYPE_SHARE_REPORT_ACK,
            Self::ShareReportError(_) => MSG_TYPE_SHARE_REPORT_ERROR,
            Self::NetworkDifficultyUpdate(_) => MSG_TYPE_NETWORK_DIFFICULTY_UPDATE,
        }
    }

    fn channel_bit(&self) -> bool {
        match self {
            Self::ShareReport(_) => CHANNEL_BIT_SHARE_REPORT,
            Self::ShareReportAck(_) => CHANNEL_BIT_SHARE_REPORT_ACK,
            Self::ShareReportError(_) => CHANNEL_BIT_SHARE_REPORT_ERROR,
            Self::NetworkDifficultyUpdate(_) => CHANNEL_BIT_NETWORK_DIFFICULTY_UPDATE,
        }
    }

    fn extension_type(&self) -> u16 {
        EHASH_EXTENSION_TYPE
    }
}

// ============================================================================
// GetSize implementation
// ============================================================================

impl GetSize for EhashMessage<'_> {
    fn get_size(&self) -> usize {
        match self {
            Self::ShareReport(m) => m.get_size(),
            Self::ShareReportAck(m) => m.get_size(),
            Self::ShareReportError(m) => m.get_size(),
            Self::NetworkDifficultyUpdate(m) => m.get_size(),
        }
    }
}

// ============================================================================
// EncodableField implementation (for serialization)
// ============================================================================

impl<'decoder> From<EhashMessage<'decoder>> for EncodableField<'decoder> {
    fn from(m: EhashMessage<'decoder>) -> Self {
        match m {
            EhashMessage::ShareReport(a) => a.into(),
            EhashMessage::ShareReportAck(a) => a.into(),
            EhashMessage::ShareReportError(a) => a.into(),
            EhashMessage::NetworkDifficultyUpdate(a) => a.into(),
        }
    }
}

// ============================================================================
// Deserialize implementation (required by NoiseTcpStream)
// ============================================================================

impl<'decoder> binary_sv2::Deserialize<'decoder> for EhashMessage<'decoder> {
    fn get_structure(_v: &[u8]) -> Result<Vec<FieldMarker>, binary_sv2::Error> {
        // This is not used directly - parsing goes through TryFrom
        unimplemented!("Use TryFrom<(Header, &mut [u8])> for parsing")
    }

    fn from_decoded_fields(_v: Vec<DecodableField<'decoder>>) -> Result<Self, binary_sv2::Error> {
        // This is not used directly - parsing goes through TryFrom
        unimplemented!("Use TryFrom<(Header, &mut [u8])> for parsing")
    }
}

// Note: Serialize is provided via From<EhashMessage> -> EncodableField
// which implements the Encodable trait that provides serialization.

// ============================================================================
// TryFrom implementations for parsing
// ============================================================================

/// Parse an EhashMessage from message type and payload bytes.
impl<'a> TryFrom<(u8, &'a mut [u8])> for EhashMessage<'a> {
    type Error = EhashParserError;

    fn try_from(v: (u8, &'a mut [u8])) -> Result<Self, Self::Error> {
        let msg_type: EhashMessageTypes = v.0.try_into()?;
        match msg_type {
            EhashMessageTypes::ShareReport => {
                let message: ShareReport<'a> = from_bytes(v.1)?;
                Ok(EhashMessage::ShareReport(message))
            }
            EhashMessageTypes::ShareReportAck => {
                let message: ShareReportAck = from_bytes(v.1)?;
                Ok(EhashMessage::ShareReportAck(message))
            }
            EhashMessageTypes::ShareReportError => {
                let message: ShareReportError = from_bytes(v.1)?;
                Ok(EhashMessage::ShareReportError(message))
            }
            EhashMessageTypes::NetworkDifficultyUpdate => {
                let message: NetworkDifficultyUpdate = from_bytes(v.1)?;
                Ok(EhashMessage::NetworkDifficultyUpdate(message))
            }
        }
    }
}

/// Parse an EhashMessage from Sv2 frame header and payload.
///
/// This is the primary parsing entry point used by NoiseTcpStream.
impl<'a> TryFrom<(Header, &'a mut [u8])> for EhashMessage<'a> {
    type Error = EhashParserError;

    fn try_from(v: (Header, &'a mut [u8])) -> Result<Self, Self::Error> {
        let header = v.0;
        let payload = v.1;
        let extension_type = header.ext_type_without_channel_msg();
        let message_type = header.msg_type();

        // Verify this is an ehash message
        if extension_type != EHASH_EXTENSION_TYPE {
            return Err(EhashParserError::WrongExtensionType(extension_type));
        }

        // Parse based on message type
        (message_type, payload).try_into()
    }
}

// ============================================================================
// TryFrom for framing (EhashMessage -> Sv2Frame)
// ============================================================================

impl<'a, B: AsMut<[u8]> + AsRef<[u8]>> TryFrom<EhashMessage<'a>> for Sv2Frame<EhashMessage<'a>, B> {
    type Error = EhashParserError;

    fn try_from(v: EhashMessage<'a>) -> Result<Self, Self::Error> {
        let extension_type = v.extension_type();
        let channel_bit = v.channel_bit();
        let message_type = v.message_type();

        Sv2Frame::from_message(v, message_type, extension_type, channel_bit)
            .ok_or(EhashParserError::BadPayloadSize)
    }
}

// ============================================================================
// From implementations for convenient message construction
// ============================================================================

impl<'a> From<ShareReport<'a>> for EhashMessage<'a> {
    fn from(v: ShareReport<'a>) -> Self {
        EhashMessage::ShareReport(v)
    }
}

impl From<ShareReportAck> for EhashMessage<'_> {
    fn from(v: ShareReportAck) -> Self {
        EhashMessage::ShareReportAck(v)
    }
}

impl From<ShareReportError> for EhashMessage<'_> {
    fn from(v: ShareReportError) -> Self {
        EhashMessage::ShareReportError(v)
    }
}

impl From<NetworkDifficultyUpdate> for EhashMessage<'_> {
    fn from(v: NetworkDifficultyUpdate) -> Self {
        EhashMessage::NetworkDifficultyUpdate(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use binary_sv2::{CompressedPubKey, U256};

    #[test]
    fn test_message_types() {
        assert_eq!(
            EhashMessageTypes::try_from(0x00).unwrap(),
            EhashMessageTypes::ShareReport
        );
        assert_eq!(
            EhashMessageTypes::try_from(0x01).unwrap(),
            EhashMessageTypes::ShareReportAck
        );
        assert_eq!(
            EhashMessageTypes::try_from(0x02).unwrap(),
            EhashMessageTypes::ShareReportError
        );
        assert_eq!(
            EhashMessageTypes::try_from(0x03).unwrap(),
            EhashMessageTypes::NetworkDifficultyUpdate
        );
        assert!(EhashMessageTypes::try_from(0x04).is_err());
    }

    #[test]
    fn test_is_sv2_message() {
        let pubkey: CompressedPubKey = vec![0x02u8; 33].try_into().unwrap();
        let share_hash: U256 = [0xab; 32].into();
        // ShareReport::new(pubkey, share_hash, share_difficulty, block_found, timestamp, channel_id, sequence_number)
        let report = ShareReport::new(pubkey, share_hash, 1000, false, 123, 1, 1);
        let msg = EhashMessage::ShareReport(report);

        assert_eq!(msg.message_type(), MSG_TYPE_SHARE_REPORT);
        assert!(msg.channel_bit());
        assert_eq!(msg.extension_type(), EHASH_EXTENSION_TYPE);
    }

    #[test]
    fn test_into_static() {
        let pubkey: CompressedPubKey = vec![0x02u8; 33].try_into().unwrap();
        let share_hash: U256 = [0xab; 32].into();
        let report = ShareReport::new(pubkey, share_hash, 1000, false, 123, 1, 1);
        let msg = EhashMessage::ShareReport(report);

        let static_msg: EhashMessage<'static> = msg.into_static();
        assert_eq!(static_msg.message_type(), MSG_TYPE_SHARE_REPORT);
    }

    #[test]
    fn test_get_size() {
        let ack = ShareReportAck::new(1, 2, 1000, 0xdeadbeef);
        let msg = EhashMessage::ShareReportAck(ack);

        // ShareReportAck: channel_id(4) + sequence_number(4) + ehash_amount(8) + quote_id_prefix(8) = 24
        assert_eq!(msg.get_size(), 24);
    }
}
