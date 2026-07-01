use thiserror::Error;

#[derive(Debug, Error, uniffi::Error)]
pub enum Error {
    #[error("Invalid QR code: {0}")]
    InvalidQr(String),

    #[error("Connection failed: {0}")]
    Connection(String),

    #[error("Pairing failed: {0}")]
    Pairing(String),

    #[error("Wallet error: {0}")]
    Wallet(String),

    #[error("Daemon error: {0}")]
    Daemon(String),

    #[error("Discovery error: {0}")]
    Discovery(String),

    #[error("Serialization error: {0}")]
    Serialization(String),
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Serialization(e.to_string())
    }
}
