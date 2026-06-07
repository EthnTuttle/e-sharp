//! Mobile companion app service.
//!
//! This module implements the daemon-side Iroh endpoint that mobile phones
//! connect to for pairing, mining status, and wallet operations.

pub mod pairing;
pub mod qr;

use crate::config::Settings;
use pairing::PairingState;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;

/// Mobile service state, shared across connection handlers.
pub struct MobileService {
    /// Pairing state (allowlist, active tokens)
    pub pairing: Arc<RwLock<PairingState>>,
    /// Daemon display name
    pub daemon_name: String,
}

impl MobileService {
    pub fn new(settings: &Settings) -> Self {
        Self {
            pairing: Arc::new(RwLock::new(PairingState::new())),
            daemon_name: settings.mint.name.clone(),
        }
    }
}
