//! Error types for the ehash-mint daemon.

use thiserror::Error;

/// Result type alias for ehash-mint operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors that can occur in the ehash-mint daemon.
#[derive(Error, Debug)]
pub enum Error {
    /// I/O error
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Configuration error
    #[error("Configuration error: {0}")]
    Config(#[from] config::ConfigError),

    /// Invalid pubkey format
    #[error("Invalid pubkey: {0}")]
    InvalidPubkey(String),

    /// Sv2 protocol error
    #[error("Sv2 protocol error: {0}")]
    Sv2Protocol(String),

    /// Noise handshake error
    #[error("Noise handshake error: {0}")]
    NoiseHandshake(String),

    /// Connection closed
    #[error("Connection closed")]
    ConnectionClosed,

    /// Channel send error
    #[error("Channel send error")]
    ChannelSend,

    /// Channel receive error
    #[error("Channel receive error")]
    ChannelRecv,

    /// Mint error
    #[error("Mint error: {0}")]
    Mint(String),

    /// Quote creation error
    #[error("Quote creation error: {0}")]
    QuoteCreation(String),

    /// Duplicate share
    #[error("Duplicate share: {0}")]
    DuplicateShare(String),

    /// Share processing error (e.g., no matching tranche)
    #[error("Share processing error: {0}")]
    ShareProcessing(String),

    /// Invalid share data
    #[error("Invalid share data: {0}")]
    InvalidShareData(String),

    /// Serialization error
    #[error("Serialization error: {0}")]
    Serialization(String),

    /// Database error
    #[error("Database error: {0}")]
    Database(String),

    /// HTTP server error
    #[error("HTTP server error: {0}")]
    Http(String),

    /// Invalid configuration
    #[error("Invalid configuration: {0}")]
    InvalidConfig(String),

    /// LDK Lightning node error
    #[error("LDK error: {0}")]
    Ldk(String),

    /// Boltz swap error
    #[error("Boltz error: {0}")]
    Boltz(String),
}

impl From<async_channel::RecvError> for Error {
    fn from(_: async_channel::RecvError) -> Self {
        Error::ChannelRecv
    }
}

impl<T> From<async_channel::SendError<T>> for Error {
    fn from(_: async_channel::SendError<T>) -> Self {
        Error::ChannelSend
    }
}
