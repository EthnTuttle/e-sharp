//! Admission policy for controlling which peers may connect.

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result};
use rand::Rng;
use serde::{Deserialize, Serialize};

/// Duration after which a pair token expires (10 minutes).
const PAIR_TOKEN_TTL_SECS: u64 = 600;

/// Maximum number of unexpired pair tokens held at once.
///
/// Generating a token past this cap evicts the oldest outstanding one, so the
/// in-memory map stays bounded however often tokens are requested.
pub const MAX_PENDING_PAIR_TOKENS: usize = 32;

/// Admission mode controlling how connections are authorized.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AdmissionMode {
    /// Accept any connection (dev/testing only).
    Open,
    /// Accept only pre-registered NodeIds.
    Allowlist,
    /// Require a valid pair token for the first connection, then add to allowlist.
    PairThenAllowlist,
}

impl Default for AdmissionMode {
    fn default() -> Self {
        Self::PairThenAllowlist
    }
}

/// Persisted admission state (written to admission.json).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AdmissionPolicyPersist {
    pub mode: AdmissionMode,
    pub allowed_node_ids: Vec<String>,
}

/// Runtime admission policy with in-memory pair token tracking.
pub struct AdmissionPolicy {
    pub mode: AdmissionMode,
    pub allowed_node_ids: Vec<String>,
    /// Active pair tokens mapped to their creation time (not serialized).
    pair_tokens: HashMap<String, Instant>,
    /// Path to the admission.json file for persistence.
    config_path: Option<std::path::PathBuf>,
}

impl AdmissionPolicy {
    /// Create a new admission policy.
    pub fn new(mode: AdmissionMode, allowed_node_ids: Vec<String>) -> Self {
        Self {
            mode,
            allowed_node_ids,
            pair_tokens: HashMap::new(),
            config_path: None,
        }
    }

    /// Load admission policy from a config directory.
    pub fn load(config_dir: &Path) -> Result<Self> {
        let path = config_dir.join("admission.json");
        let mut policy = if path.exists() {
            let data = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            let persist: AdmissionPolicyPersist = serde_json::from_str(&data)
                .with_context(|| format!("parsing {}", path.display()))?;
            Self {
                mode: persist.mode,
                allowed_node_ids: persist.allowed_node_ids,
                pair_tokens: HashMap::new(),
                config_path: Some(path),
            }
        } else {
            Self {
                mode: AdmissionMode::default(),
                allowed_node_ids: Vec::new(),
                pair_tokens: HashMap::new(),
                config_path: Some(path),
            }
        };
        // Ensure config_path is set
        if policy.config_path.is_none() {
            policy.config_path = Some(config_dir.join("admission.json"));
        }
        Ok(policy)
    }

    /// Save the admission policy to disk.
    pub fn save(&self) -> Result<()> {
        if let Some(ref path) = self.config_path {
            let persist = AdmissionPolicyPersist {
                mode: self.mode.clone(),
                allowed_node_ids: self.allowed_node_ids.clone(),
            };
            let data = serde_json::to_string_pretty(&persist)?;
            std::fs::write(path, data)
                .with_context(|| format!("writing {}", path.display()))?;
        }
        Ok(())
    }

    /// Check if a peer is allowed to connect.
    pub fn allows(&self, peer_id_str: &str) -> bool {
        match self.mode {
            AdmissionMode::Open => true,
            AdmissionMode::Allowlist | AdmissionMode::PairThenAllowlist => {
                self.allowed_node_ids.iter().any(|id| id == peer_id_str)
            }
        }
    }

    /// Validate a pair token and, if valid, add the peer to the allowlist.
    ///
    /// Returns `true` if the token is valid and the peer was added.
    pub fn validate_pair_token(&mut self, token: &str, peer_id: &str) -> bool {
        if self.mode != AdmissionMode::PairThenAllowlist {
            return false;
        }

        if let Some(created_at) = self.pair_tokens.remove(token) {
            let elapsed = created_at.elapsed().as_secs();
            if elapsed <= PAIR_TOKEN_TTL_SECS {
                // Token is valid - add peer to allowlist
                if !self.allowed_node_ids.iter().any(|id| id == peer_id) {
                    self.allowed_node_ids.push(peer_id.to_string());
                    // Best-effort persist
                    let _ = self.save();
                }
                return true;
            }
        }
        false
    }

    /// Generate a new pair token (32 random bytes, hex-encoded).
    ///
    /// Expired tokens are dropped first. If [`MAX_PENDING_PAIR_TOKENS`] are
    /// still outstanding, the oldest is evicted to make room.
    pub fn generate_pair_token(&mut self) -> String {
        self.cleanup_expired_tokens();
        while self.pair_tokens.len() >= MAX_PENDING_PAIR_TOKENS {
            let oldest = self
                .pair_tokens
                .iter()
                .min_by_key(|(_, created_at)| **created_at)
                .map(|(token, _)| token.clone());
            match oldest {
                Some(token) => {
                    self.pair_tokens.remove(&token);
                }
                None => break,
            }
        }

        let mut rng = rand::thread_rng();
        let mut bytes = [0u8; 32];
        rng.fill(&mut bytes);
        let token = hex_encode(&bytes);
        self.pair_tokens.insert(token.clone(), Instant::now());
        token
    }

    /// Number of pair tokens currently held (expired ones included until the
    /// next cleanup).
    pub fn pending_pair_tokens(&self) -> usize {
        self.pair_tokens.len()
    }

    /// Remove expired pair tokens from the in-memory map.
    pub fn cleanup_expired_tokens(&mut self) {
        self.pair_tokens.retain(|_, created_at| {
            created_at.elapsed().as_secs() <= PAIR_TOKEN_TTL_SECS
        });
    }
}

/// Simple hex encoding (no external dependency needed).
fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_open_allows_any() {
        let policy = AdmissionPolicy::new(AdmissionMode::Open, vec![]);
        assert!(policy.allows("any_node_id"));
    }

    #[test]
    fn test_allowlist_rejects_unknown() {
        let policy = AdmissionPolicy::new(
            AdmissionMode::Allowlist,
            vec!["known_node".to_string()],
        );
        assert!(policy.allows("known_node"));
        assert!(!policy.allows("unknown_node"));
    }

    #[test]
    fn test_pair_token_flow() {
        let mut policy = AdmissionPolicy::new(AdmissionMode::PairThenAllowlist, vec![]);
        assert!(!policy.allows("new_peer"));

        let token = policy.generate_pair_token();
        assert!(policy.validate_pair_token(&token, "new_peer"));
        assert!(policy.allows("new_peer"));

        // Token is consumed - second use fails
        assert!(!policy.validate_pair_token(&token, "another_peer"));
    }

    #[test]
    fn test_generate_token_length() {
        let mut policy = AdmissionPolicy::new(AdmissionMode::PairThenAllowlist, vec![]);
        let token = policy.generate_pair_token();
        // 32 bytes = 64 hex chars
        assert_eq!(token.len(), 64);
    }

    #[test]
    fn test_pending_tokens_are_capped() {
        let mut policy = AdmissionPolicy::new(AdmissionMode::PairThenAllowlist, vec![]);
        let first = policy.generate_pair_token();
        let mut last = String::new();
        for _ in 0..(MAX_PENDING_PAIR_TOKENS * 4) {
            last = policy.generate_pair_token();
        }
        assert_eq!(policy.pending_pair_tokens(), MAX_PENDING_PAIR_TOKENS);
        // The oldest token was evicted; the newest is still valid.
        assert!(!policy.validate_pair_token(&first, "peer_a"));
        assert!(policy.validate_pair_token(&last, "peer_b"));
    }

    #[test]
    fn test_expired_tokens_are_dropped_on_generate() {
        let mut policy = AdmissionPolicy::new(AdmissionMode::PairThenAllowlist, vec![]);
        let stale = policy.generate_pair_token();
        let backdated = Instant::now()
            .checked_sub(std::time::Duration::from_secs(PAIR_TOKEN_TTL_SECS + 1))
            .expect("monotonic clock far enough from its origin");
        policy.pair_tokens.insert(stale.clone(), backdated);

        policy.generate_pair_token();
        assert_eq!(policy.pending_pair_tokens(), 1);
        assert!(!policy.validate_pair_token(&stale, "peer"));
    }

    #[test]
    fn test_load_save_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let mut policy = AdmissionPolicy::load(dir.path()).unwrap();
        policy.allowed_node_ids.push("test_node".to_string());
        policy.save().unwrap();

        let loaded = AdmissionPolicy::load(dir.path()).unwrap();
        assert_eq!(loaded.allowed_node_ids, vec!["test_node".to_string()]);
    }
}
