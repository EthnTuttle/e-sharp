//! # ehash-sv2
//!
//! Sv2 message types and framing for the ehash protocol.
//!
//! This crate provides the message definitions and Sv2 protocol integration
//! for communication between JDC (Job Declarator Client) and ehash-mint.
//!
//! ## Message Types
//!
//! - [`ShareReport`] - Regular share submission (no block found)
//! - [`BlockFoundReport`] - Share that found a valid Bitcoin block
//!
//! Both messages are fire-and-forget: JDC sends, mint processes, no ack/error.
//!
//! ## Wire Format
//!
//! Both message types have identical 73-byte format:
//! - `pubkey` (33 bytes): Miner's compressed secp256k1 public key
//! - `share_hash` (32 bytes): SHA256d hash of the share (for deduplication)
//! - `difficulty_ratio` (8 bytes): Pre-computed share_difficulty / network_difficulty
//!
//! The message type (0x00 vs 0x01) indicates whether a block was found.
//!
//! ## Usage with NoiseTcpStream
//!
//! ```ignore
//! use ehash_sv2::{EhashMessage, ShareReport, BlockFoundReport};
//! use stratum_apps::network_helpers::noise_stream::NoiseTcpStream;
//!
//! // Connect to mint
//! let stream = NoiseTcpStream::<EhashMessage>::new(tcp_stream, role).await?;
//!
//! // Send share report
//! let report = ShareReport::new(pubkey, share_hash, difficulty_ratio);
//! let message: EhashMessage = report.into();
//! let frame: Sv2Frame<EhashMessage, _> = message.try_into()?;
//! stream.write_frame(frame.into()).await?;
//! ```
//!
//! ## Extension Type
//!
//! Ehash uses extension_type `0x0100` (256) to avoid conflicts with standard
//! Sv2 extensions.

// Re-export binary_sv2 at crate root so derive macros can find it
pub use binary_sv2;

pub mod messages;
pub mod parser;

// Re-export main types
pub use messages::{
    BlockFoundReport,
    ChainTipUpdate,
    RegisterChannelPubkey,
    ShareReport,
    // Constants
    CHAIN_TIP_UPDATE_SIZE,
    CHANNEL_BIT_BLOCK_FOUND_REPORT,
    CHANNEL_BIT_CHAIN_TIP_UPDATE,
    CHANNEL_BIT_REGISTER_CHANNEL_PUBKEY,
    CHANNEL_BIT_SHARE_REPORT,
    EHASH_EXTENSION_TYPE,
    MSG_TYPE_BLOCK_FOUND_REPORT,
    MSG_TYPE_CHAIN_TIP_UPDATE,
    MSG_TYPE_REGISTER_CHANNEL_PUBKEY,
    MSG_TYPE_SHARE_REPORT,
    REGISTER_CHANNEL_PUBKEY_SIZE,
    SHARE_REPORT_SIZE,
};

pub use parser::{EhashMessage, EhashMessageTypes, EhashParserError};

// Re-export framing types for convenience
pub use framing_sv2::framing::Sv2Frame;
pub use framing_sv2::header::Header;

/// Type alias for ehash Sv2 frames with Vec<u8> buffer.
pub type EhashFrame<'a> = Sv2Frame<EhashMessage<'a>, Vec<u8>>;

/// Type alias for static ehash messages (no borrowed data).
pub type StaticEhashMessage = EhashMessage<'static>;
