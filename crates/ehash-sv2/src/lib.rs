//! # ehash-sv2
//!
//! Sv2 message types and framing for the ehash protocol.
//!
//! This crate provides the message definitions and Sv2 protocol integration
//! for communication between JDC (Job Declarator Client) and ehash-mint.
//!
//! ## Message Types
//!
//! - [`ShareReport`] - Sent from JDC to mint when a valid share is submitted
//! - [`ShareReportAck`] - Acknowledgment with ecash amount and quote ID
//! - [`ShareReportError`] - Error response for failed share reports
//!
//! ## Usage with NoiseTcpStream
//!
//! ```ignore
//! use ehash_sv2::{EhashMessage, ShareReport};
//! use stratum_apps::network_helpers::noise_stream::NoiseTcpStream;
//!
//! // Connect to mint
//! let stream = NoiseTcpStream::<EhashMessage>::new(tcp_stream, role).await?;
//!
//! // Send share report
//! let report = ShareReport::new(...);
//! let message: EhashMessage = report.into();
//! let frame: Sv2Frame<EhashMessage, _> = message.try_into()?;
//! stream.write_frame(frame.into()).await?;
//! ```
//!
//! ## Extension Type
//!
//! Ehash uses extension_type `0x0100` (256) to avoid conflicts with standard
//! Sv2 extensions. The channel_msg bit is set for all messages since they
//! are channel-specific.

// Re-export binary_sv2 at crate root so derive macros can find it
pub use binary_sv2;

pub mod messages;
pub mod parser;

// Re-export main types
pub use messages::{
    NetworkDifficultyUpdate,
    ShareReport,
    ShareReportAck,
    ShareReportError,
    // Constants
    CHANNEL_BIT_NETWORK_DIFFICULTY_UPDATE,
    CHANNEL_BIT_SHARE_REPORT,
    CHANNEL_BIT_SHARE_REPORT_ACK,
    CHANNEL_BIT_SHARE_REPORT_ERROR,
    DIFFICULTY_SCALE,
    EHASH_EXTENSION_TYPE,
    MSG_TYPE_NETWORK_DIFFICULTY_UPDATE,
    MSG_TYPE_SHARE_REPORT,
    MSG_TYPE_SHARE_REPORT_ACK,
    MSG_TYPE_SHARE_REPORT_ERROR,
};

pub use parser::{EhashMessage, EhashMessageTypes, EhashParserError};

// Re-export framing types for convenience
pub use framing_sv2::framing::Sv2Frame;
pub use framing_sv2::header::Header;

/// Type alias for ehash Sv2 frames with Vec<u8> buffer.
pub type EhashFrame<'a> = Sv2Frame<EhashMessage<'a>, Vec<u8>>;

/// Type alias for static ehash messages (no borrowed data).
pub type StaticEhashMessage = EhashMessage<'static>;
