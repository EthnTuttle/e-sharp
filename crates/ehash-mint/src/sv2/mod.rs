//! Sv2 listener module for receiving mining share reports from JDC.
//!
//! This module provides the listener that accepts connections from JDC
//! instances and receives ShareReport messages.
//!
//! Two listener implementations are available:
//! - `Sv2Listener`: Simple raw TCP listener (for testing)
//! - `NoiseSv2Listener`: Full Sv2 Noise-encrypted listener (production)

pub mod listener;
pub mod noise_listener;

// Re-export message types from ehash-sv2
pub use ehash_sv2::{
    EhashMessage, EhashMessageTypes, EhashParserError,
    NetworkDifficultyUpdate, ShareReport, ShareReportAck, ShareReportError,
    CHANNEL_BIT_NETWORK_DIFFICULTY_UPDATE, CHANNEL_BIT_SHARE_REPORT,
    CHANNEL_BIT_SHARE_REPORT_ACK, CHANNEL_BIT_SHARE_REPORT_ERROR,
    DIFFICULTY_SCALE, EHASH_EXTENSION_TYPE,
    MSG_TYPE_NETWORK_DIFFICULTY_UPDATE, MSG_TYPE_SHARE_REPORT,
    MSG_TYPE_SHARE_REPORT_ACK, MSG_TYPE_SHARE_REPORT_ERROR,
};

pub use listener::{ShareReportData, ShareReportEvent, Sv2Listener, SHARE_REPORT_SIZE};
pub use noise_listener::NoiseSv2Listener;

// Keep the old messages module for backward compatibility during transition
// TODO: Remove once all code is migrated
pub mod messages;
