//! Local proof storage for the mobile wallet.
//!
//! Persists cashu proofs as JSON on the filesystem. Compatible with the
//! `TokenStore` / `StoredProof` format used by ehash-cli so tokens are
//! portable between forge and mobile stores.
//!
//! The file holds bearer secrets, so it is never truncated in place: saves
//! go through a temp file, fsync and rename, every read-modify-write holds
//! an exclusive lock on `<file>.lock`, and an unreadable file is backed up
//! and reported instead of being treated as empty.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use cashu::nuts::nut00::Token;
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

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

/// One blinded output sent to the mint, with the secrets to unblind it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingOutput {
    pub amount: u64,
    pub keyset_id: String,
    /// Blinded message `B_` (hex).
    pub blinded: String,
    pub secret: String,
    /// Blinding factor `r` (hex).
    pub r: String,
}

/// A swap whose outputs were sent to the mint but whose fresh proofs are
/// not stored yet. Written before the swap request and cleared in the same
/// write that stores the proofs, so a lost response can be recovered with
/// NUT-09 restore.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingSwap {
    pub id: String,
    pub created_at: u64,
    pub mint_url: String,
    /// Secrets of the stored proofs spent by the swap.
    pub inputs: Vec<String>,
    pub outputs: Vec<PendingOutput>,
}

/// Local proof store backed by a JSON file.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ProofStore {
    /// All stored proofs.
    pub proofs: Vec<StoredProof>,
    /// Swaps in flight (see [`PendingSwap`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_swaps: Vec<PendingSwap>,
}

impl ProofStore {
    /// Load the store from the given file path.
    ///
    /// A missing file is an empty store. Any other failure is an error: an
    /// unparseable file is first copied to `<file>.corrupt-<ts>` and left
    /// untouched, since saving over it would destroy every proof.
    pub fn load(path: &PathBuf) -> Result<Self, Error> {
        let json = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(Error::Storage(format!("Failed to read proof store: {}", e))),
        };
        serde_json::from_slice(&json).map_err(|e| {
            let backup = backup_corrupt(path, &json)
                .map(|p| format!("backup at {}", p.display()))
                .unwrap_or_else(|be| format!("backup failed: {}", be));
            Error::Storage(format!(
                "Proof store {} is unreadable ({}); refusing to overwrite it ({})",
                path.display(),
                e,
                backup
            ))
        })
    }

    /// Save the store atomically (temp file, fsync, rename, fsync dir).
    ///
    /// Prefer [`ProofStore::with_locked`] for read-modify-write.
    pub fn save(&self, path: &Path) -> Result<(), Error> {
        let json = serde_json::to_vec_pretty(self)
            .map_err(|e| Error::Storage(format!("Failed to serialize proof store: {}", e)))?;
        atomic_write(path, &json)
            .map_err(|e| Error::Storage(format!("Failed to write proof store: {}", e)))
    }

    /// Runs `f` on the current store under an exclusive lock and saves the
    /// result atomically. Nothing is written if loading or `f` fails.
    pub fn with_locked<T>(
        path: &PathBuf,
        f: impl FnOnce(&mut ProofStore) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let _lock = StoreLock::acquire(path)
            .map_err(|e| Error::Storage(format!("Failed to lock proof store: {}", e)))?;
        let mut store = Self::load(path)?;
        let out = f(&mut store)?;
        store.save(path)?;
        Ok(out)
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

    /// Add proofs to the store, skipping any whose secret is already present.
    pub fn add_proofs(&mut self, proofs: Vec<StoredProof>) {
        let mut known: std::collections::HashSet<String> =
            self.proofs.iter().map(|p| p.secret.clone()).collect();
        for p in proofs {
            if known.insert(p.secret.clone()) {
                self.proofs.push(p);
            }
        }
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

/// Atomically replaces `path` with `bytes` (mode 0600 on unix).
fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = parent_dir(path);
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut tmp = tempfile::Builder::new()
        .prefix(&format!(".{name}."))
        .suffix(".tmp")
        .tempfile_in(parent)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)?;
    #[cfg(unix)]
    File::open(parent)?.sync_all()?;
    Ok(())
}

fn parent_dir(path: &Path) -> &Path {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// Copies an unreadable store aside (once per distinct content).
fn backup_corrupt(path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let prefix = format!("{name}.corrupt-");
    if let Ok(entries) = fs::read_dir(parent_dir(path)) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix)
                && fs::read(entry.path()).is_ok_and(|b| b == bytes)
            {
                return Ok(entry.path());
            }
        }
    }
    let mut dest = path.with_file_name(format!("{prefix}{}", now_secs()));
    let mut n = 1;
    while dest.exists() {
        dest = path.with_file_name(format!("{prefix}{}.{n}", now_secs()));
        n += 1;
    }
    atomic_write(&dest, bytes)?;
    Ok(dest)
}

pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Exclusive advisory lock on `<file>.lock`, held until dropped.
struct StoreLock {
    file: File,
}

impl StoreLock {
    fn acquire(path: &Path) -> std::io::Result<Self> {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".lock");
        let lock_path = path.with_file_name(name);
        fs::create_dir_all(parent_dir(&lock_path))?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)?;
        file.lock_exclusive()?;
        Ok(Self { file })
    }
}

impl Drop for StoreLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.file);
    }
}

/// Result of importing a cashu token.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ImportResult {
    /// Total amount imported.
    pub amount: u64,
    /// Number of proofs imported.
    pub proof_count: u32,
    /// Currency unit of the token (`ehash-t{i}`, legacy `ehash`, or empty
    /// when the token does not name one).
    pub unit: String,
}

/// Import a cashuA/cashuB token string into the local proof store.
///
/// Parses the token, extracts proofs, and persists them to the store file.
/// This is a simplified import that stores proofs directly without keyset
/// verification or swap. Every proof is stored unswapped; the mobile app
/// then calls `swap_pending_proofs`, which swaps the proofs on their unit's
/// active keyset and leaves the rest unswapped (the mint refuses to swap
/// them). A token in a non-ehash unit (e.g. `sat`) is refused.
#[uniffi::export]
pub fn import_token(token_str: &str, store_path: &str) -> Result<ImportResult, Error> {
    let token = Token::from_str(token_str).map_err(|e| Error::InvalidToken(format!("{}", e)))?;

    let unit = token
        .unit()
        .map(|u| u.to_string().to_ascii_lowercase())
        .unwrap_or_default();
    if !unit.is_empty() && crate::units::ehash_unit_kind(&unit).is_none() {
        return Err(Error::InvalidToken(format!(
            "token unit '{}' is not an ehash unit",
            unit
        )));
    }

    // Extract mint URL
    let mint_url = token.mint_url().map(|u| u.to_string()).unwrap_or_default();

    // Extract proofs directly from the token structure.
    // We access the internal V3/V4 structure to avoid needing KeySetInfo
    // for the short-to-long keyset ID conversion.
    let stored_proofs: Vec<StoredProof> = match &token {
        Token::TokenV3(v3) => v3
            .token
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
            .collect(),
        Token::TokenV4(v4) => v4
            .token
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
            .collect(),
    };

    let amount: u64 = stored_proofs.iter().map(|p| p.amount).sum();
    let proof_count = stored_proofs.len() as u32;

    info!(
        "Importing token: {} {}, {} proofs into {}",
        amount,
        if unit.is_empty() { "ehash" } else { &unit },
        proof_count,
        store_path
    );

    // Add the proofs under the store lock
    let path = PathBuf::from(store_path);
    ProofStore::with_locked(&path, |store| {
        store.add_proofs(stored_proofs);
        Ok(())
    })?;

    Ok(ImportResult {
        amount,
        proof_count,
        unit,
    })
}

/// Get the total local balance from the proof store.
///
/// Returns 0 if the store cannot be read (the error is logged; use
/// [`get_stored_proofs`] to surface it).
#[uniffi::export]
pub fn get_local_balance(store_path: &str) -> u64 {
    let path = PathBuf::from(store_path);
    match ProofStore::load(&path) {
        Ok(s) => s.balance(),
        Err(e) => {
            warn!("get_local_balance: {}", e);
            0
        }
    }
}

/// Get the balance of proofs that have not been swapped.
///
/// Returns 0 if the store cannot be read (the error is logged).
#[uniffi::export]
pub fn get_unswapped_balance(store_path: &str) -> u64 {
    let path = PathBuf::from(store_path);
    match ProofStore::load(&path) {
        Ok(s) => s.unswapped_balance(),
        Err(e) => {
            warn!("get_unswapped_balance: {}", e);
            0
        }
    }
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

    fn proof(secret: &str, amount: u64) -> StoredProof {
        StoredProof {
            amount,
            keyset_id: "ks1".to_string(),
            secret: secret.to_string(),
            c: "c".to_string(),
            mint_url: "http://mint".to_string(),
            swapped: false,
        }
    }

    #[test]
    fn corrupt_store_is_an_error_and_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("proofs.json");
        std::fs::write(&path, b"{\"proofs\": [{\"amount\": 5").unwrap();

        assert!(ProofStore::load(&path).is_err());
        let res = ProofStore::with_locked(&path, |s| {
            s.add_proofs(vec![proof("new", 1)]);
            Ok(())
        });
        assert!(res.is_err());
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"{\"proofs\": [{\"amount\": 5"
        );
        let backups = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("proofs.json.corrupt-")
            })
            .count();
        assert_eq!(backups, 1);
    }

    #[test]
    fn concurrent_imports_lose_no_proofs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("proofs.json");
        let handles: Vec<_> = (0..8)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for i in 0..25 {
                        ProofStore::with_locked(&path, |s| {
                            s.add_proofs(vec![proof(&format!("{t}-{i}"), 1)]);
                            Ok(())
                        })
                        .unwrap();
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(ProofStore::load(&path).unwrap().balance(), 200);
    }

    #[test]
    fn add_proofs_skips_duplicates() {
        let mut store = ProofStore::default();
        store.add_proofs(vec![proof("a", 1), proof("b", 2)]);
        store.add_proofs(vec![proof("a", 1)]);
        assert_eq!(store.balance(), 3);
    }

    #[test]
    fn test_get_local_balance_missing_file() {
        assert_eq!(get_local_balance("/tmp/does_not_exist_proof_store.json"), 0);
    }

    fn token_in(unit: &str) -> String {
        use cashu::nuts::nut00::Proof;
        use cashu::nuts::nut02::Id;
        use cashu::nuts::CurrencyUnit;
        let id = Id::from_bytes(&[0, 1, 2, 3, 4, 5, 6, 7]).unwrap();
        let proof = Proof::new(
            cashu::Amount::from(8u64),
            id,
            cashu::secret::Secret::generate(),
            cashu::SecretKey::generate().public_key(),
        );
        Token::new(
            "http://mint.test".parse().unwrap(),
            vec![proof],
            None,
            CurrencyUnit::from_str(unit).unwrap(),
        )
        .to_string()
    }

    #[test]
    fn import_reports_the_token_unit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("proofs.json");
        let res = import_token(&token_in("ehash-t2"), path.to_str().unwrap()).unwrap();
        assert_eq!(res.unit, "ehash-t2");
        assert_eq!(res.amount, 8);
        let store = ProofStore::load(&path).unwrap();
        assert_eq!(store.unswapped_balance(), 8);
    }

    #[test]
    fn import_refuses_non_ehash_units() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("proofs.json");
        let err = import_token(&token_in("sat"), path.to_str().unwrap()).unwrap_err();
        assert!(matches!(err, Error::InvalidToken(_)), "{err:?}");
        assert!(!path.exists());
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
