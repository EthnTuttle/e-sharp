//! Local proof storage for the mobile wallet.
//!
//! Persists cashu proofs as JSON on the filesystem. Compatible with the
//! `TokenStore` / `StoredProof` format used by ehash-cli so tokens are
//! portable between forge and mobile stores.

use std::path::PathBuf;
use std::str::FromStr;

use cashu::nuts::nut00::Token;
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::error::Error;

/// A stored ecash proof (token).
///
/// Field names match ehash-cli's `StoredProof` for cross-device portability.
#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct StoredProof {
    /// Amount of the proof.
    pub amount: u64,
    /// Keyset ID (string representation).
    pub keyset_id: String,
    /// Secret (the actual secret string).
    pub secret: String,
    /// C value (hex encoded compressed pubkey).
    pub c: String,
    /// Mint URL this proof is from.
    pub mint_url: String,
    /// Whether this proof has been swapped for freshness.
    pub swapped: bool,
}

/// Local proof store backed by a JSON file.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ProofStore {
    /// All stored proofs.
    pub proofs: Vec<StoredProof>,
}

impl ProofStore {
    /// Load the store from the given file path.
    /// Returns an empty store if the file does not exist.
    pub fn load(path: &PathBuf) -> Result<Self, Error> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let json = std::fs::read_to_string(path)
            .map_err(|e| Error::Storage(format!("Failed to read proof store: {}", e)))?;
        serde_json::from_str(&json)
            .map_err(|e| Error::Storage(format!("Invalid proof store format: {}", e)))
    }

    /// Save the store to the given file path.
    pub fn save(&self, path: &PathBuf) -> Result<(), Error> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| Error::Storage(format!("Failed to create directory: {}", e)))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| Error::Storage(format!("Failed to serialize proof store: {}", e)))?;
        std::fs::write(path, json)
            .map_err(|e| Error::Storage(format!("Failed to write proof store: {}", e)))?;
        Ok(())
    }

    /// Total balance across all proofs.
    pub fn balance(&self) -> u64 {
        self.proofs.iter().map(|p| p.amount).sum()
    }

    /// Balance of proofs that have not been swapped.
    pub fn unswapped_balance(&self) -> u64 {
        self.proofs
            .iter()
            .filter(|p| !p.swapped)
            .map(|p| p.amount)
            .sum()
    }

    /// Add proofs to the store.
    pub fn add_proofs(&mut self, proofs: Vec<StoredProof>) {
        self.proofs.extend(proofs);
    }

    /// Mark proofs as swapped by their secrets.
    pub fn mark_swapped(&mut self, secrets: &[String]) {
        for proof in self.proofs.iter_mut() {
            if secrets.contains(&proof.secret) {
                proof.swapped = true;
            }
        }
    }
}

/// Result of importing a cashu token.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ImportResult {
    /// Total amount imported.
    pub amount: u64,
    /// Number of proofs imported.
    pub proof_count: u32,
}

/// Import a cashuA/cashuB token string into the local proof store.
///
/// Parses the token, extracts proofs, and persists them to the store file.
/// This is a simplified import that stores proofs directly without keyset
/// verification or swap (the mobile app can swap later if needed).
#[uniffi::export]
pub fn import_token(token_str: &str, store_path: &str) -> Result<ImportResult, Error> {
    let token = Token::from_str(token_str)
        .map_err(|e| Error::InvalidToken(format!("{}", e)))?;

    // Extract mint URL
    let mint_url = token
        .mint_url()
        .map(|u| u.to_string())
        .unwrap_or_default();

    // Extract proofs directly from the token structure.
    // We access the internal V3/V4 structure to avoid needing KeySetInfo
    // for the short-to-long keyset ID conversion.
    let stored_proofs: Vec<StoredProof> = match &token {
        Token::TokenV3(v3) => {
            v3.token
                .iter()
                .flat_map(|t| {
                    let token_mint = t.mint.to_string();
                    t.proofs.iter().map(move |p| StoredProof {
                        amount: p.amount.into(),
                        keyset_id: p.keyset_id.to_string(),
                        secret: p.secret.to_string(),
                        c: p.c.to_string(),
                        mint_url: token_mint.clone(),
                        swapped: false,
                    })
                })
                .collect()
        }
        Token::TokenV4(v4) => {
            v4.token
                .iter()
                .flat_map(|t| {
                    let keyset_id = t.keyset_id.to_string();
                    let mint = mint_url.clone();
                    t.proofs.iter().map(move |p| StoredProof {
                        amount: p.amount.into(),
                        keyset_id: keyset_id.clone(),
                        secret: p.secret.to_string(),
                        c: p.c.to_string(),
                        mint_url: mint.clone(),
                        swapped: false,
                    })
                })
                .collect()
        }
    };

    let amount: u64 = stored_proofs.iter().map(|p| p.amount).sum();
    let proof_count = stored_proofs.len() as u32;

    info!(
        "Importing token: {} ehash, {} proofs from {}",
        amount, proof_count, store_path
    );

    // Load existing store, add proofs, save
    let path = PathBuf::from(store_path);
    let mut store = ProofStore::load(&path)?;
    store.add_proofs(stored_proofs);
    store.save(&path)?;

    Ok(ImportResult {
        amount,
        proof_count,
    })
}

/// Get the total local balance from the proof store.
#[uniffi::export]
pub fn get_local_balance(store_path: &str) -> u64 {
    let path = PathBuf::from(store_path);
    ProofStore::load(&path).map(|s| s.balance()).unwrap_or(0)
}

/// Get the balance of proofs that have not been swapped.
#[uniffi::export]
pub fn get_unswapped_balance(store_path: &str) -> u64 {
    let path = PathBuf::from(store_path);
    ProofStore::load(&path)
        .map(|s| s.unswapped_balance())
        .unwrap_or(0)
}

/// Get all stored proofs from the proof store.
#[uniffi::export]
pub fn get_stored_proofs(store_path: &str) -> Result<Vec<StoredProof>, Error> {
    let path = PathBuf::from(store_path);
    let store = ProofStore::load(&path)?;
    Ok(store.proofs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_proof_store_default_empty() {
        let store = ProofStore::default();
        assert_eq!(store.balance(), 0);
        assert_eq!(store.unswapped_balance(), 0);
        assert!(store.proofs.is_empty());
    }

    #[test]
    fn test_proof_store_add_and_balance() {
        let mut store = ProofStore::default();
        store.add_proofs(vec![
            StoredProof {
                amount: 100,
                keyset_id: "ks1".to_string(),
                secret: "s1".to_string(),
                c: "c1".to_string(),
                mint_url: "http://mint".to_string(),
                swapped: false,
            },
            StoredProof {
                amount: 200,
                keyset_id: "ks1".to_string(),
                secret: "s2".to_string(),
                c: "c2".to_string(),
                mint_url: "http://mint".to_string(),
                swapped: false,
            },
        ]);
        assert_eq!(store.balance(), 300);
        assert_eq!(store.unswapped_balance(), 300);
    }

    #[test]
    fn test_mark_swapped() {
        let mut store = ProofStore::default();
        store.add_proofs(vec![
            StoredProof {
                amount: 100,
                keyset_id: "ks1".to_string(),
                secret: "s1".to_string(),
                c: "c1".to_string(),
                mint_url: "http://mint".to_string(),
                swapped: false,
            },
            StoredProof {
                amount: 200,
                keyset_id: "ks1".to_string(),
                secret: "s2".to_string(),
                c: "c2".to_string(),
                mint_url: "http://mint".to_string(),
                swapped: false,
            },
        ]);
        store.mark_swapped(&["s1".to_string()]);
        assert_eq!(store.balance(), 300);
        assert_eq!(store.unswapped_balance(), 200);
    }

    #[test]
    fn test_load_nonexistent_path() {
        let path = PathBuf::from("/tmp/nonexistent_proof_store_test.json");
        let store = ProofStore::load(&path).unwrap();
        assert_eq!(store.balance(), 0);
    }

    #[test]
    fn test_save_and_load_roundtrip() {
        let path = PathBuf::from("/tmp/ehash_mobile_core_proof_store_test.json");
        // Clean up any previous test run
        let _ = std::fs::remove_file(&path);

        let mut store = ProofStore::default();
        store.add_proofs(vec![StoredProof {
            amount: 42,
            keyset_id: "ks_test".to_string(),
            secret: "secret_abc".to_string(),
            c: "c_abc".to_string(),
            mint_url: "http://localhost:3338".to_string(),
            swapped: false,
        }]);
        store.save(&path).unwrap();

        let loaded = ProofStore::load(&path).unwrap();
        assert_eq!(loaded.balance(), 42);
        assert_eq!(loaded.proofs.len(), 1);
        assert_eq!(loaded.proofs[0].secret, "secret_abc");

        // Clean up
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn test_get_local_balance_missing_file() {
        assert_eq!(get_local_balance("/tmp/does_not_exist_proof_store.json"), 0);
    }

    #[test]
    fn test_invalid_token_string() {
        let result = import_token("not_a_real_token", "/tmp/ehash_test_import.json");
        assert!(result.is_err());
        match result.unwrap_err() {
            Error::InvalidToken(_) => {}
            other => panic!("Expected InvalidToken, got: {:?}", other),
        }
    }
}
