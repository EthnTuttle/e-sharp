//! Wallet management for the development environment.
//!
//! Initializes a deterministic wallet based on the data directory path,
//! so the same data directory always produces the same wallet.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ehash_cli::{load_wallet_from, save_wallet_to, wallet_exists_at, Wallet};
use tracing::info;

/// Wallet file name within the data directory.
const WALLET_FILENAME: &str = "wallet.json";

/// Returns the wallet path within the data directory.
pub fn wallet_path(data_dir: &Path) -> PathBuf {
    data_dir.join(WALLET_FILENAME)
}

/// Initialize or load a wallet for the development environment.
///
/// If a wallet already exists at the data directory, it is loaded.
/// Otherwise, a new deterministic wallet is created based on the data directory path.
///
/// The deterministic seed is derived from the canonical path of the data directory,
/// ensuring the same directory always produces the same wallet.
pub fn init_or_load_wallet(data_dir: &Path) -> Result<Wallet> {
    let path = wallet_path(data_dir);

    if wallet_exists_at(&path) {
        info!("Loading existing wallet from {:?}", path);
        let wallet = load_wallet_from(&path)?;
        info!("Wallet loaded: {}", wallet.public_key_hpub());
        return Ok(wallet);
    }

    // Create a deterministic wallet from the data directory path
    let seed = derive_seed_from_path(data_dir);
    let wallet = Wallet::from_seed(&seed).context("Failed to create wallet from seed")?;

    // Save the wallet
    save_wallet_to(&wallet, &path)?;
    info!("Created new wallet at {:?}", path);
    info!("Wallet hpub: {}", wallet.public_key_hpub());

    Ok(wallet)
}

/// Derive a deterministic 32-byte seed from a path.
///
/// Uses SHA256 of the canonical path (or the path as-is if canonicalization fails)
/// prefixed with "ehash-dev-wallet" to create a unique seed.
fn derive_seed_from_path(path: &Path) -> [u8; 32] {
    use sha2::{Digest, Sha256};

    // Use canonical path if available for consistency
    let path_to_hash = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let path_str = path_to_hash.to_string_lossy();

    let mut hasher = Sha256::new();
    hasher.update(b"ehash-dev-wallet:");
    hasher.update(path_str.as_bytes());

    let result = hasher.finalize();
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&result);
    seed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_derive_seed_deterministic() {
        let path1 = PathBuf::from("/tmp/test-dir-1");
        let path2 = PathBuf::from("/tmp/test-dir-1");
        let path3 = PathBuf::from("/tmp/test-dir-2");

        let seed1 = derive_seed_from_path(&path1);
        let seed2 = derive_seed_from_path(&path2);
        let seed3 = derive_seed_from_path(&path3);

        // Same path should produce same seed
        assert_eq!(seed1, seed2);

        // Different paths should produce different seeds
        assert_ne!(seed1, seed3);
    }

    #[test]
    fn test_wallet_path() {
        let data_dir = PathBuf::from("/tmp/ehash-dev-test");
        let path = wallet_path(&data_dir);
        assert_eq!(path, PathBuf::from("/tmp/ehash-dev-test/wallet.json"));
    }
}
