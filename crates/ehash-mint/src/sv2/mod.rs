//! Sv2 listener module for receiving mining share reports from JDC.
//!
//! This module provides the listener that accepts connections from JDC
//! instances and receives ShareReport and BlockFoundReport messages.
//!
//! Two listener implementations are available:
//! - `Sv2Listener`: Simple raw TCP listener (for testing)
//! - `NoiseSv2Listener`: Full Sv2 Noise-encrypted listener (production)

pub mod listener;
pub mod noise_listener;

// Re-export message types from ehash-sv2
pub use ehash_sv2::{
    BlockFoundReport, EhashMessage, EhashMessageTypes, EhashParserError, ShareReport,
    CHANNEL_BIT_BLOCK_FOUND_REPORT, CHANNEL_BIT_SHARE_REPORT, EHASH_EXTENSION_TYPE,
    MSG_TYPE_BLOCK_FOUND_REPORT, MSG_TYPE_SHARE_REPORT, SHARE_REPORT_SIZE,
};

pub use listener::{BlockFoundEvent, ChainTipUpdateEvent, ShareReportData, ShareReportEvent, Sv2Listener};
pub use noise_listener::NoiseSv2Listener;
