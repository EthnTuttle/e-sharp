//! Sv2 listener module for receiving mining share reports from JDC.
//!
//! This module provides the listener that accepts connections from JDC
//! instances and receives EhashShareReport messages.
//!
//! Two listener implementations are available:
//! - `Sv2Listener`: Simple raw TCP listener (for testing)
//! - `NoiseSv2Listener`: Full Sv2 Noise-encrypted listener (production)

pub mod listener;
pub mod messages;
pub mod noise_listener;

pub use listener::{ShareReportData, ShareReportEvent, Sv2Listener, EHASH_SHARE_REPORT_SIZE};
pub use messages::{
    EhashShareReport, EhashShareReportAck, EhashShareReportError, DIFFICULTY_SCALE,
    EHASH_EXTENSION_TYPE, MSG_TYPE_EHASH_SHARE_REPORT, MSG_TYPE_EHASH_SHARE_REPORT_ACK,
    MSG_TYPE_EHASH_SHARE_REPORT_ERROR,
};
pub use noise_listener::NoiseSv2Listener;
