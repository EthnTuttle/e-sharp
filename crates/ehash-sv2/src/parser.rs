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
use framing_sv2::{framing::MessageFrame, header::Header};
use parsers_sv2::IsSv2Message;

use crate::messages::{
    BlockFoundReport, BlockFoundReportOwned, ChainTipUpdate, ChainTipUpdateOwned,
    MintConnectionSetup, MintConnectionSetupOwned, RegisterChannelPubkey,
    RegisterChannelPubkeyOwned, ShareReport, ShareReportOwned, CHANNEL_BIT_BLOCK_FOUND_REPORT,
    CHANNEL_BIT_CHAIN_TIP_UPDATE, CHANNEL_BIT_MINT_CONNECTION_SETUP,
    CHANNEL_BIT_REGISTER_CHANNEL_PUBKEY, CHANNEL_BIT_SHARE_REPORT, EHASH_EXTENSION_TYPE,
    MSG_TYPE_BLOCK_FOUND_REPORT, MSG_TYPE_CHAIN_TIP_UPDATE, MSG_TYPE_MINT_CONNECTION_SETUP,
    MSG_TYPE_REGISTER_CHANNEL_PUBKEY, MSG_TYPE_SHARE_REPORT,
};

/// Error type for ehash message parsing.
#[derive(Debug, Clone)]
pub enum EhashParserError {
    /// Unknown message type.
    UnexpectedMessage(u8),
    /// Binary deserialization error (rendered to a string because
    /// `binary_sv2::Error` is not `Clone`).
    BinarySv2(String),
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
        Self::BinarySv2(format!("{e:?}"))
    }
}

/// Message type enum for parsing raw bytes into messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EhashMessageTypes {
    ShareReport = MSG_TYPE_SHARE_REPORT,
    BlockFoundReport = MSG_TYPE_BLOCK_FOUND_REPORT,
    RegisterChannelPubkey = MSG_TYPE_REGISTER_CHANNEL_PUBKEY,
    ChainTipUpdate = MSG_TYPE_CHAIN_TIP_UPDATE,
    MintConnectionSetup = MSG_TYPE_MINT_CONNECTION_SETUP,
}

impl TryFrom<u8> for EhashMessageTypes {
    type Error = EhashParserError;

    fn try_from(v: u8) -> Result<Self, Self::Error> {
        match v {
            MSG_TYPE_SHARE_REPORT => Ok(Self::ShareReport),
            MSG_TYPE_BLOCK_FOUND_REPORT => Ok(Self::BlockFoundReport),
            MSG_TYPE_REGISTER_CHANNEL_PUBKEY => Ok(Self::RegisterChannelPubkey),
            MSG_TYPE_CHAIN_TIP_UPDATE => Ok(Self::ChainTipUpdate),
            MSG_TYPE_MINT_CONNECTION_SETUP => Ok(Self::MintConnectionSetup),
            _ => Err(EhashParserError::UnexpectedMessage(v)),
        }
    }
}

/// Ehash protocol messages (extension_type = EHASH_EXTENSION_TYPE).
///
/// This enum wraps all ehash-specific Sv2 messages and implements the
/// necessary traits for framing and transmission over NoiseTcpStream.
///
/// # Message Types
/// - `ShareReport` (0x00): Regular share submission
/// - `BlockFoundReport` (0x01): Share that found a valid Bitcoin block
/// - `RegisterChannelPubkey` (0x02): Register hpub for a channel (translator→JDC)
/// - `ChainTipUpdate` (0x03): New chain tip notification for keyset lifecycle
/// - `MintConnectionSetup` (0x04): Mint→JDC setup message sent after handshake
///
/// # Design
/// - Fire-and-forget: JDC sends, mint processes, no acknowledgments
/// - Block found status encoded in message type (not a separate field)
#[derive(Clone, Debug)]
pub enum EhashMessage<'a> {
    /// Share report from JDC to mint (regular share, no block found).
    ShareReport(ShareReport<'a>),
    /// Block found report from JDC to mint (share found a block!).
    BlockFoundReport(BlockFoundReport<'a>),
    /// Register a pubkey for a channel (translator to JDC).
    RegisterChannelPubkey(RegisterChannelPubkey<'a>),
    /// Chain tip update from JDC to mint (new block on the chain).
    ChainTipUpdate(ChainTipUpdate<'a>),
    /// Setup message from mint to JDC containing coinbase scriptPubKey.
    MintConnectionSetup(MintConnectionSetup<'a>),
}

impl fmt::Display for EhashMessage<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShareReport(m) => write!(f, "{}", m),
            Self::BlockFoundReport(m) => write!(f, "{}", m),
            Self::RegisterChannelPubkey(m) => write!(f, "{}", m),
            Self::ChainTipUpdate(m) => write!(f, "{}", m),
            Self::MintConnectionSetup(m) => write!(f, "{}", m),
        }
    }
}

/// Owned counterpart of [`EhashMessage`], holding the `*Owned` message mirrors
/// generated by `binary_sv2`'s derive. Use it wherever a message must outlive
/// the buffer it was decoded from (channels, queues, spawned tasks).
#[derive(Clone, Debug)]
pub enum EhashMessageOwned {
    /// Share report from JDC to mint (regular share, no block found).
    ShareReport(ShareReportOwned),
    /// Block found report from JDC to mint.
    BlockFoundReport(BlockFoundReportOwned),
    /// Register a pubkey for a channel (translator to JDC).
    RegisterChannelPubkey(RegisterChannelPubkeyOwned),
    /// Chain tip update from JDC to mint.
    ChainTipUpdate(ChainTipUpdateOwned),
    /// Setup message from mint to JDC containing coinbase scriptPubKey.
    MintConnectionSetup(MintConnectionSetupOwned),
}

impl EhashMessage<'_> {
    /// Convert into the owned representation (copies all borrowed data).
    pub fn into_owned(self) -> EhashMessageOwned {
        match self {
            Self::ShareReport(m) => EhashMessageOwned::ShareReport(m.into_owned()),
            Self::BlockFoundReport(m) => EhashMessageOwned::BlockFoundReport(m.into_owned()),
            Self::RegisterChannelPubkey(m) => {
                EhashMessageOwned::RegisterChannelPubkey(m.into_owned())
            }
            Self::ChainTipUpdate(m) => EhashMessageOwned::ChainTipUpdate(m.into_owned()),
            Self::MintConnectionSetup(m) => EhashMessageOwned::MintConnectionSetup(m.into_owned()),
        }
    }

    /// Returns true if this message represents a block-finding share.
    pub fn is_block_found(&self) -> bool {
        matches!(self, Self::BlockFoundReport(_))
    }

    /// Returns true if this message is a chain tip update.
    pub fn is_chain_tip_update(&self) -> bool {
        matches!(self, Self::ChainTipUpdate(_))
    }

    /// Returns true if this message is a mint connection setup.
    pub fn is_mint_connection_setup(&self) -> bool {
        matches!(self, Self::MintConnectionSetup(_))
    }

    /// Get the difficulty ratio from share report types.
    /// Returns None for non-share messages.
    pub fn difficulty_ratio(&self) -> Option<f64> {
        match self {
            Self::ShareReport(m) => Some(m.difficulty_ratio()),
            Self::BlockFoundReport(m) => Some(m.difficulty_ratio()),
            Self::RegisterChannelPubkey(_) => None,
            Self::ChainTipUpdate(_) => None,
            Self::MintConnectionSetup(_) => None,
        }
    }

    /// Get the pubkey bytes from share/register messages.
    /// Panics for ChainTipUpdate/MintConnectionSetup.
    pub fn pubkey_bytes(&self) -> &[u8] {
        match self {
            Self::ShareReport(m) => m.pubkey_bytes(),
            Self::BlockFoundReport(m) => m.pubkey_bytes(),
            Self::RegisterChannelPubkey(m) => m.pubkey_bytes(),
            Self::ChainTipUpdate(_) => panic!("ChainTipUpdate has no pubkey"),
            Self::MintConnectionSetup(_) => panic!("MintConnectionSetup has no pubkey"),
        }
    }

    /// Get the share hash bytes from share report types.
    /// Returns None for non-share messages.
    pub fn share_hash_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::ShareReport(m) => Some(m.share_hash_bytes()),
            Self::BlockFoundReport(m) => Some(m.share_hash_bytes()),
            Self::RegisterChannelPubkey(_) => None,
            Self::ChainTipUpdate(_) => None,
            Self::MintConnectionSetup(_) => None,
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
            Self::BlockFoundReport(_) => MSG_TYPE_BLOCK_FOUND_REPORT,
            Self::RegisterChannelPubkey(_) => MSG_TYPE_REGISTER_CHANNEL_PUBKEY,
            Self::ChainTipUpdate(_) => MSG_TYPE_CHAIN_TIP_UPDATE,
            Self::MintConnectionSetup(_) => MSG_TYPE_MINT_CONNECTION_SETUP,
        }
    }

    fn channel_bit(&self) -> bool {
        match self {
            Self::ShareReport(_) => CHANNEL_BIT_SHARE_REPORT,
            Self::BlockFoundReport(_) => CHANNEL_BIT_BLOCK_FOUND_REPORT,
            Self::RegisterChannelPubkey(_) => CHANNEL_BIT_REGISTER_CHANNEL_PUBKEY,
            Self::ChainTipUpdate(_) => CHANNEL_BIT_CHAIN_TIP_UPDATE,
            Self::MintConnectionSetup(_) => CHANNEL_BIT_MINT_CONNECTION_SETUP,
        }
    }

    fn extension_type(&self) -> u16 {
        EHASH_EXTENSION_TYPE
    }
}

impl IsSv2Message for EhashMessageOwned {
    fn message_type(&self) -> u8 {
        match self {
            Self::ShareReport(_) => MSG_TYPE_SHARE_REPORT,
            Self::BlockFoundReport(_) => MSG_TYPE_BLOCK_FOUND_REPORT,
            Self::RegisterChannelPubkey(_) => MSG_TYPE_REGISTER_CHANNEL_PUBKEY,
            Self::ChainTipUpdate(_) => MSG_TYPE_CHAIN_TIP_UPDATE,
            Self::MintConnectionSetup(_) => MSG_TYPE_MINT_CONNECTION_SETUP,
        }
    }

    fn channel_bit(&self) -> bool {
        match self {
            Self::ShareReport(_) => CHANNEL_BIT_SHARE_REPORT,
            Self::BlockFoundReport(_) => CHANNEL_BIT_BLOCK_FOUND_REPORT,
            Self::RegisterChannelPubkey(_) => CHANNEL_BIT_REGISTER_CHANNEL_PUBKEY,
            Self::ChainTipUpdate(_) => CHANNEL_BIT_CHAIN_TIP_UPDATE,
            Self::MintConnectionSetup(_) => CHANNEL_BIT_MINT_CONNECTION_SETUP,
        }
    }

    fn extension_type(&self) -> u16 {
        EHASH_EXTENSION_TYPE
    }
}

impl GetSize for EhashMessageOwned {
    fn get_size(&self) -> usize {
        match self {
            Self::ShareReport(m) => m.get_size(),
            Self::BlockFoundReport(m) => m.get_size(),
            Self::RegisterChannelPubkey(m) => m.get_size(),
            Self::ChainTipUpdate(m) => m.get_size(),
            Self::MintConnectionSetup(m) => m.get_size(),
        }
    }
}

impl<'a> From<EhashMessageOwned> for EncodableField<'a> {
    fn from(m: EhashMessageOwned) -> Self {
        match m {
            EhashMessageOwned::ShareReport(a) => a.into(),
            EhashMessageOwned::BlockFoundReport(a) => a.into(),
            EhashMessageOwned::RegisterChannelPubkey(a) => a.into(),
            EhashMessageOwned::ChainTipUpdate(a) => a.into(),
            EhashMessageOwned::MintConnectionSetup(a) => a.into(),
        }
    }
}

// ============================================================================
// GetSize implementation
// ============================================================================

impl GetSize for EhashMessage<'_> {
    fn get_size(&self) -> usize {
        match self {
            Self::ShareReport(m) => m.get_size(),
            Self::BlockFoundReport(m) => m.get_size(),
            Self::RegisterChannelPubkey(m) => m.get_size(),
            Self::ChainTipUpdate(m) => m.get_size(),
            Self::MintConnectionSetup(m) => m.get_size(),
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
            EhashMessage::BlockFoundReport(a) => a.into(),
            EhashMessage::RegisterChannelPubkey(a) => a.into(),
            EhashMessage::ChainTipUpdate(a) => a.into(),
            EhashMessage::MintConnectionSetup(a) => a.into(),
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
            EhashMessageTypes::BlockFoundReport => {
                let message: BlockFoundReport<'a> = from_bytes(v.1)?;
                Ok(EhashMessage::BlockFoundReport(message))
            }
            EhashMessageTypes::RegisterChannelPubkey => {
                let message: RegisterChannelPubkey<'a> = from_bytes(v.1)?;
                Ok(EhashMessage::RegisterChannelPubkey(message))
            }
            EhashMessageTypes::ChainTipUpdate => {
                let message: ChainTipUpdate<'a> = from_bytes(v.1)?;
                Ok(EhashMessage::ChainTipUpdate(message))
            }
            EhashMessageTypes::MintConnectionSetup => {
                let message: MintConnectionSetup<'a> = from_bytes(v.1)?;
                Ok(EhashMessage::MintConnectionSetup(message))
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
// TryFrom for framing (EhashMessage -> MessageFrame)
// ============================================================================

impl<'a> TryFrom<EhashMessage<'a>> for MessageFrame<EhashMessage<'a>> {
    type Error = EhashParserError;

    fn try_from(v: EhashMessage<'a>) -> Result<Self, Self::Error> {
        let extension_type = v.extension_type();
        let channel_bit = v.channel_bit();
        let message_type = v.message_type();

        MessageFrame::from_message(v, message_type, extension_type, channel_bit)
            .map_err(|_| EhashParserError::BadPayloadSize)
    }
}

impl TryFrom<EhashMessageOwned> for MessageFrame<EhashMessageOwned> {
    type Error = EhashParserError;

    fn try_from(v: EhashMessageOwned) -> Result<Self, Self::Error> {
        let extension_type = v.extension_type();
        let channel_bit = v.channel_bit();
        let message_type = v.message_type();

        MessageFrame::from_message(v, message_type, extension_type, channel_bit)
            .map_err(|_| EhashParserError::BadPayloadSize)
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

impl<'a> From<BlockFoundReport<'a>> for EhashMessage<'a> {
    fn from(v: BlockFoundReport<'a>) -> Self {
        EhashMessage::BlockFoundReport(v)
    }
}

impl<'a> From<RegisterChannelPubkey<'a>> for EhashMessage<'a> {
    fn from(v: RegisterChannelPubkey<'a>) -> Self {
        EhashMessage::RegisterChannelPubkey(v)
    }
}

impl<'a> From<ChainTipUpdate<'a>> for EhashMessage<'a> {
    fn from(v: ChainTipUpdate<'a>) -> Self {
        EhashMessage::ChainTipUpdate(v)
    }
}

impl<'a> From<MintConnectionSetup<'a>> for EhashMessage<'a> {
    fn from(v: MintConnectionSetup<'a>) -> Self {
        EhashMessage::MintConnectionSetup(v)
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
            EhashMessageTypes::BlockFoundReport
        );
        assert_eq!(
            EhashMessageTypes::try_from(0x02).unwrap(),
            EhashMessageTypes::RegisterChannelPubkey
        );
        assert_eq!(
            EhashMessageTypes::try_from(0x03).unwrap(),
            EhashMessageTypes::ChainTipUpdate
        );
        assert_eq!(
            EhashMessageTypes::try_from(0x04).unwrap(),
            EhashMessageTypes::MintConnectionSetup
        );
        // 0x05 and beyond are invalid
        assert!(EhashMessageTypes::try_from(0x05).is_err());
        assert!(EhashMessageTypes::try_from(0xff).is_err());
    }

    #[test]
    fn test_is_sv2_message_share_report() {
        let pubkey: CompressedPubKey = (&[0x02u8; 33]).into();
        let share_hash: U256 = (&[0xab; 32]).into();
        let report = ShareReport::new(pubkey, share_hash, 1e-6);
        let msg = EhashMessage::ShareReport(report);

        assert_eq!(msg.message_type(), MSG_TYPE_SHARE_REPORT);
        assert!(!msg.channel_bit()); // Connection-level message
        assert_eq!(msg.extension_type(), EHASH_EXTENSION_TYPE);
        assert!(!msg.is_block_found());
    }

    #[test]
    fn test_is_sv2_message_block_found() {
        let pubkey: CompressedPubKey = (&[0x03u8; 33]).into();
        let share_hash: U256 = (&[0xcd; 32]).into();
        let report = BlockFoundReport::new(pubkey, share_hash, 1.0);
        let msg = EhashMessage::BlockFoundReport(report);

        assert_eq!(msg.message_type(), MSG_TYPE_BLOCK_FOUND_REPORT);
        assert!(!msg.channel_bit());
        assert_eq!(msg.extension_type(), EHASH_EXTENSION_TYPE);
        assert!(msg.is_block_found());
    }

    #[test]
    fn test_into_owned() {
        let pubkey: CompressedPubKey = (&[0x02u8; 33]).into();
        let share_hash: U256 = (&[0xab; 32]).into();
        let report = ShareReport::new(pubkey, share_hash, 1e-6);
        let msg = EhashMessage::ShareReport(report);

        let owned_msg: EhashMessageOwned = msg.into_owned();
        assert_eq!(owned_msg.message_type(), MSG_TYPE_SHARE_REPORT);
    }

    #[test]
    fn test_get_size() {
        let pubkey: CompressedPubKey = (&[0x02u8; 33]).into();
        let share_hash: U256 = (&[0xab; 32]).into();
        let report = ShareReport::new(pubkey, share_hash, 1e-6);
        let msg = EhashMessage::ShareReport(report);

        // ShareReport: pubkey(33) + share_hash(32) + difficulty_ratio(8) = 73
        assert_eq!(msg.get_size(), 73);
    }

    #[test]
    fn test_helper_methods() {
        let pubkey: CompressedPubKey = (&[0x02u8; 33]).into();
        let share_hash: U256 = (&[0xab; 32]).into();
        let ratio = 1.5e-6;
        let report = ShareReport::new(pubkey, share_hash, ratio);
        let msg = EhashMessage::ShareReport(report);

        assert_eq!(msg.pubkey_bytes().len(), 33);
        assert_eq!(msg.share_hash_bytes().unwrap().len(), 32);
        assert!((msg.difficulty_ratio().unwrap() - ratio).abs() < 1e-15);
    }

    #[test]
    fn test_register_channel_pubkey() {
        let pubkey: CompressedPubKey = (&[0x02u8; 33]).into();
        let msg = RegisterChannelPubkey::new(42, pubkey);

        assert_eq!(msg.channel_id, 42);
        assert_eq!(msg.pubkey_bytes().len(), 33);

        let ehash_msg = EhashMessage::RegisterChannelPubkey(msg);
        assert_eq!(ehash_msg.message_type(), MSG_TYPE_REGISTER_CHANNEL_PUBKEY);
        assert!(!ehash_msg.channel_bit());
        assert_eq!(ehash_msg.extension_type(), EHASH_EXTENSION_TYPE);
        // RegisterChannelPubkey doesn't have share_hash or difficulty_ratio
        assert!(ehash_msg.share_hash_bytes().is_none());
        assert!(ehash_msg.difficulty_ratio().is_none());
    }

    #[test]
    fn test_register_channel_pubkey_size() {
        let pubkey: CompressedPubKey = (&[0x02u8; 33]).into();
        let msg = RegisterChannelPubkey::new(1, pubkey);
        let ehash_msg = EhashMessage::RegisterChannelPubkey(msg);

        // RegisterChannelPubkey: channel_id(4) + pubkey(33) = 37
        assert_eq!(ehash_msg.get_size(), 37);
    }

    #[test]
    fn test_chain_tip_update() {
        let prev_hash: U256 = (&[0xab; 32]).into();
        let height = 850_000u64;
        let n_bits = 0x1703_1abcu32;
        let msg = ChainTipUpdate::new(prev_hash, height, n_bits);

        assert_eq!(msg.height, height);
        assert_eq!(msg.n_bits, n_bits);
        assert!(msg.has_height());
        assert_eq!(msg.prev_hash_bytes().len(), 32);

        let ehash_msg = EhashMessage::ChainTipUpdate(msg);
        assert_eq!(ehash_msg.message_type(), MSG_TYPE_CHAIN_TIP_UPDATE);
        assert!(!ehash_msg.channel_bit());
        assert_eq!(ehash_msg.extension_type(), EHASH_EXTENSION_TYPE);
        assert!(ehash_msg.is_chain_tip_update());
        assert!(!ehash_msg.is_block_found());
        // ChainTipUpdate doesn't have share_hash or difficulty_ratio
        assert!(ehash_msg.share_hash_bytes().is_none());
        assert!(ehash_msg.difficulty_ratio().is_none());
    }

    #[test]
    fn test_chain_tip_update_size() {
        let prev_hash: U256 = (&[0xcd; 32]).into();
        let msg = ChainTipUpdate::new(prev_hash, 123456, 0x1703_1abc);
        let ehash_msg = EhashMessage::ChainTipUpdate(msg);

        // ChainTipUpdate: prev_hash(32) + height(8) + n_bits(4) = 44
        assert_eq!(ehash_msg.get_size(), crate::messages::CHAIN_TIP_UPDATE_SIZE);
        assert_eq!(ehash_msg.get_size(), 44);
    }

    #[test]
    fn test_chain_tip_update_roundtrip_preserves_n_bits() {
        use binary_sv2::{from_bytes, to_bytes};

        let prev_hash: U256 = (&[0x7f; 32]).into();
        let n_bits = 0x1703_1abcu32;
        let mut encoded = to_bytes(ChainTipUpdate::new(prev_hash, 901_234, n_bits)).unwrap();
        assert_eq!(encoded.len(), crate::messages::CHAIN_TIP_UPDATE_SIZE);

        let decoded: ChainTipUpdate = from_bytes(&mut encoded[..]).unwrap();
        assert_eq!(decoded.height, 901_234);
        assert_eq!(decoded.n_bits, n_bits);
        assert_eq!(decoded.prev_hash_array(), [0x7f; 32]);
    }

    #[test]
    fn test_chain_tip_update_height_unknown_sentinel() {
        let prev_hash: U256 = (&[0x11; 32]).into();
        let msg = ChainTipUpdate::new(prev_hash, crate::messages::HEIGHT_UNKNOWN, 0x1703_1abc);
        assert!(!msg.has_height());
    }

    #[test]
    fn test_chain_tip_update_into_owned() {
        let prev_hash: U256 = (&[0xef; 32]).into();
        let msg = ChainTipUpdate::new(prev_hash, 999_999, 0x1703_1abc);
        let ehash_msg = EhashMessage::ChainTipUpdate(msg);

        let owned_msg: EhashMessageOwned = ehash_msg.into_owned();
        assert_eq!(owned_msg.message_type(), MSG_TYPE_CHAIN_TIP_UPDATE);
        if let EhashMessageOwned::ChainTipUpdate(m) = owned_msg {
            assert_eq!(m.height, 999_999);
            assert_eq!(m.n_bits, 0x1703_1abc);
        } else {
            panic!("expected ChainTipUpdate after into_owned");
        }
    }

    #[test]
    fn test_mint_connection_setup_message_type() {
        use binary_sv2::B0255;
        // 22-byte P2WPKH script
        let script: Vec<u8> = {
            let mut v = vec![0x00u8, 0x14];
            v.extend_from_slice(&[0xabu8; 20]);
            v
        };
        let b0255 = B0255::new(&script).unwrap();
        let msg = MintConnectionSetup::new(b0255);
        let ehash_msg = EhashMessage::MintConnectionSetup(msg);

        assert_eq!(ehash_msg.message_type(), MSG_TYPE_MINT_CONNECTION_SETUP);
        assert!(!ehash_msg.channel_bit());
        assert_eq!(ehash_msg.extension_type(), EHASH_EXTENSION_TYPE);
        assert!(ehash_msg.is_mint_connection_setup());
        assert!(!ehash_msg.is_block_found());
        assert!(!ehash_msg.is_chain_tip_update());
        assert!(ehash_msg.share_hash_bytes().is_none());
        assert!(ehash_msg.difficulty_ratio().is_none());
    }

    #[test]
    fn test_mint_connection_setup_into_owned() {
        use binary_sv2::B0255;
        let script: Vec<u8> = {
            let mut v = vec![0x51u8, 0x20];
            v.extend_from_slice(&[0xcdu8; 32]);
            v
        };
        let b0255 = B0255::new(&script).unwrap();
        let msg = MintConnectionSetup::new(b0255);
        let ehash_msg = EhashMessage::MintConnectionSetup(msg);

        let owned_msg: EhashMessageOwned = ehash_msg.into_owned();
        assert_eq!(owned_msg.message_type(), MSG_TYPE_MINT_CONNECTION_SETUP);
        assert!(matches!(
            owned_msg,
            EhashMessageOwned::MintConnectionSetup(_)
        ));
    }
}
