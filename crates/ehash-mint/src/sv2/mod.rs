//! Sv2 listener module for receiving mining share reports from JDC.
//!
//! This module provides the listener that accepts connections from JDC
//! instances and receives EhashShareReport messages.

pub mod listener;
pub mod messages;

pub use listener::{ShareReportData, ShareReportEvent, Sv2Listener, EHASH_SHARE_REPORT_SIZE};
pub use messages::{
    EhashShareReport, EhashShareReportAck, EhashShareReportError, DIFFICULTY_SCALE,
    EHASH_EXTENSION_TYPE, MSG_TYPE_EHASH_SHARE_REPORT, MSG_TYPE_EHASH_SHARE_REPORT_ACK,
    MSG_TYPE_EHASH_SHARE_REPORT_ERROR,
};
