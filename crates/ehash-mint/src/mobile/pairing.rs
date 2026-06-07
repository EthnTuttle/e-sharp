//! Pairing state management.
//!
//! Handles one-time pairing tokens and the NodeId allowlist for
//! authorized mobile connections.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// Active pairing token with expiry.
struct PendingPair {
    token: String,
    created_at: u64,
    expiry_secs: u64,
}

/// A paired device entry.
#[derive(Debug, Clone)]
pub struct PairedDevice {
    pub node_id: String,
    pub hpub: String,
    pub paired_at: u64,
}

/// Manages pairing tokens and the device allowlist.
pub struct PairingState {
    /// Pending (unused) pairing tokens
    pending_tokens: Vec<PendingPair>,
    /// Paired devices by NodeId
    paired_devices: HashMap<String, PairedDevice>,
    /// Default token expiry (seconds)
    token_expiry_secs: u64,
}

impl PairingState {
    pub fn new() -> Self {
        Self {
            pending_tokens: Vec::new(),
            paired_devices: HashMap::new(),
            token_expiry_secs: 600, // 10 minutes
        }
    }

    /// Generate a new one-time pairing token.
    pub fn generate_token(&mut self) -> String {
        let token = hex::encode(rand::random::<[u8; 32]>());
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        self.pending_tokens.push(PendingPair {
            token: token.clone(),
            created_at: now,
            expiry_secs: self.token_expiry_secs,
        });
        token
    }

    /// Validate and consume a pairing token. Returns true if valid.
    pub fn consume_token(&mut self, token: &str) -> bool {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        if let Some(pos) = self.pending_tokens.iter().position(|p| {
            p.token == token && now.saturating_sub(p.created_at) < p.expiry_secs
        }) {
            self.pending_tokens.remove(pos);
            true
        } else {
            false
        }
    }

    /// Register a paired device after successful token validation.
    pub fn register_device(&mut self, node_id: String, hpub: String) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        self.paired_devices.insert(node_id.clone(), PairedDevice {
            node_id,
            hpub,
            paired_at: now,
        });
    }

    /// Check if a NodeId is in the paired allowlist.
    pub fn is_paired(&self, node_id: &str) -> bool {
        self.paired_devices.contains_key(node_id)
    }

    /// Revoke a paired device.
    pub fn revoke_device(&mut self, node_id: &str) -> bool {
        self.paired_devices.remove(node_id).is_some()
    }

    /// List all paired devices.
    pub fn list_devices(&self) -> Vec<&PairedDevice> {
        self.paired_devices.values().collect()
    }

    /// Prune expired pending tokens.
    pub fn prune_expired(&mut self) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        self.pending_tokens.retain(|p| now.saturating_sub(p.created_at) < p.expiry_secs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_and_consume_token() {
        let mut state = PairingState::new();
        let token = state.generate_token();
        assert_eq!(token.len(), 64); // 32 bytes hex
        assert!(state.consume_token(&token));
        // Can't reuse
        assert!(!state.consume_token(&token));
    }

    #[test]
    fn test_register_and_check_device() {
        let mut state = PairingState::new();
        assert!(!state.is_paired("node1"));
        state.register_device("node1".to_string(), "hpub1test".to_string());
        assert!(state.is_paired("node1"));
    }

    #[test]
    fn test_revoke_device() {
        let mut state = PairingState::new();
        state.register_device("node1".to_string(), "hpub1test".to_string());
        assert!(state.revoke_device("node1"));
        assert!(!state.is_paired("node1"));
    }

    #[test]
    fn test_invalid_token_rejected() {
        let mut state = PairingState::new();
        state.generate_token();
        assert!(!state.consume_token("wrong_token"));
    }
}
