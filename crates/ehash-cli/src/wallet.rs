//! Wallet key management for ehash-cli.
//!
//! Handles generation, storage, and signing with secp256k1 keypairs.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use bitcoin::secp256k1::{self, Keypair, PublicKey, Secp256k1, SecretKey};
use cashu::nuts::SecretKey as CashuSecretKey;
use ehash_core::EhashPubkey;
use serde::{Deserialize, Serialize};

use crate::store_io;

/// Wallet data stored on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletData {
    /// Secret key in hex format.
    pub secret_key: String,
}

/// In-memory wallet with loaded keypair.
#[derive(Debug, Clone)]
pub struct Wallet {
    /// The secp256k1 keypair.
    pub keypair: Keypair,
}

impl Wallet {
    /// Creates a new wallet with a randomly generated keypair.
    pub fn generate() -> Self {
        let secp = Secp256k1::new();
        let keypair = Keypair::new(&secp, &mut rand::thread_rng());
        Self { keypair }
    }

    /// Creates a wallet from an existing secret key.
    pub fn from_secret_key(secret_key: SecretKey) -> Self {
        let secp = Secp256k1::new();
        let keypair = Keypair::from_secret_key(&secp, &secret_key);
        Self { keypair }
    }

    /// Imports a wallet from a hex-encoded secret key.
    pub fn from_hex(hex_key: &str) -> Result<Self> {
        let bytes = hex::decode(hex_key).context("Invalid hex in secret key")?;
        let secret_key =
            SecretKey::from_slice(&bytes).context("Invalid secret key (must be 32 bytes)")?;
        Ok(Self::from_secret_key(secret_key))
    }

    /// Creates a wallet from a 32-byte seed.
    pub fn from_seed(seed: &[u8; 32]) -> Result<Self> {
        let secret_key =
            SecretKey::from_slice(seed).context("Invalid seed (must produce valid secret key)")?;
        Ok(Self::from_secret_key(secret_key))
    }

    /// Returns the public key.
    pub fn public_key(&self) -> PublicKey {
        self.keypair.public_key()
    }

    /// Returns the secret key.
    pub fn secret_key(&self) -> SecretKey {
        self.keypair.secret_key()
    }

    /// Returns the public key as an EhashPubkey.
    pub fn ehash_pubkey(&self) -> EhashPubkey {
        let compressed = self.public_key().serialize();
        EhashPubkey::new(compressed).expect("valid compressed pubkey from secp256k1")
    }

    /// Returns the compressed public key as 33 bytes.
    pub fn public_key_bytes(&self) -> [u8; 33] {
        self.public_key().serialize()
    }

    /// Returns the public key as hex.
    pub fn public_key_hex(&self) -> String {
        hex::encode(self.public_key_bytes())
    }

    /// Returns the public key as bech32 hpub format.
    pub fn public_key_hpub(&self) -> String {
        self.ehash_pubkey().to_bech32()
    }

    /// Signs a message using BIP340 Schnorr signature.
    ///
    /// Returns the signature as 64-byte hex string.
    pub fn sign_schnorr(&self, message: &[u8; 32]) -> String {
        let secp = Secp256k1::new();
        let msg = secp256k1::Message::from_digest(*message);
        let sig = secp.sign_schnorr(&msg, &self.keypair);
        hex::encode(sig.serialize())
    }

    /// Returns a cashu-compatible secret key.
    ///
    /// This allows direct use with cashu's signing functions without
    /// converting through hex.
    pub fn cashu_secret_key(&self) -> CashuSecretKey {
        self.secret_key().into()
    }

    /// Converts to serializable wallet data.
    fn to_wallet_data(&self) -> WalletData {
        WalletData {
            secret_key: hex::encode(self.secret_key().secret_bytes()),
        }
    }

    /// Creates from wallet data.
    fn from_wallet_data(data: &WalletData) -> Result<Self> {
        Self::from_hex(&data.secret_key)
    }
}

/// Returns the default ehash config directory (~/.ehash).
pub fn config_dir() -> Result<PathBuf> {
    let home = dirs::home_dir().context("Could not determine home directory")?;
    Ok(home.join(".ehash"))
}

/// Returns the wallet file path (~/.ehash/wallet.json).
pub fn wallet_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("wallet.json"))
}

/// Checks if a wallet exists at the specified path.
pub fn wallet_exists_at(path: &std::path::Path) -> bool {
    path.exists()
}

/// Saves a new wallet to the specified path (atomically, mode 0600).
///
/// Refuses to replace an existing file (`ErrorKind::AlreadyExists`): the
/// key may be the only way to redeem PAID quotes locked to it (NUT-20).
/// Use [`save_wallet_to_overwrite`] to replace a key deliberately.
pub fn save_wallet_to(wallet: &Wallet, path: &Path) -> Result<()> {
    let json = serde_json::to_string_pretty(&wallet.to_wallet_data())?;
    store_io::atomic_write_new(path, json.as_bytes(), Some(0o600))
        .with_context(|| format!("Failed to save wallet to {:?}", path))
}

/// Saves a wallet, replacing any existing one. The old file is first
/// copied to `wallet.json.replaced-<ts>` so the key it held is not lost.
pub fn save_wallet_to_overwrite(wallet: &Wallet, path: &Path) -> Result<()> {
    if path.exists() {
        store_io::quarantine(path, "replaced").context("Failed to back up existing wallet")?;
    }
    let json = serde_json::to_string_pretty(&wallet.to_wallet_data())?;
    store_io::atomic_write(path, json.as_bytes(), Some(0o600))
        .with_context(|| format!("Failed to save wallet to {:?}", path))
}

/// Loads a wallet from the specified path.
pub fn load_wallet_from(path: &Path) -> Result<Wallet> {
    let json = fs::read_to_string(path).context("Failed to read wallet file")?;
    let data: WalletData = serde_json::from_str(&json).context("Invalid wallet file format")?;
    Wallet::from_wallet_data(&data)
}

/// Why [`load_wallet_checked`] could not produce a wallet.
#[derive(Debug)]
pub enum WalletLoadError {
    /// No wallet file: onboarding may create one.
    NotFound,
    /// The file exists but cannot be read or parsed. It must not be
    /// replaced without the user's consent.
    Unreadable(anyhow::Error),
}

impl std::fmt::Display for WalletLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => f.write_str("wallet file not found"),
            Self::Unreadable(e) => write!(f, "wallet file unreadable: {:#}", e),
        }
    }
}

/// Loads a wallet, telling a missing file apart from a damaged one.
pub fn load_wallet_checked(path: &Path) -> std::result::Result<Wallet, WalletLoadError> {
    match fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(WalletLoadError::NotFound),
        _ => load_wallet_from(path).map_err(WalletLoadError::Unreadable),
    }
}

/// Moves a damaged wallet file aside to `wallet.json.corrupt-<ts>` so a new
/// one can be created. The bytes are kept; nothing is deleted.
pub fn quarantine_wallet(path: &Path) -> Result<PathBuf> {
    let backup = store_io::quarantine(path, "corrupt").context("Failed to back up wallet")?;
    fs::remove_file(path).context("Failed to move damaged wallet aside")?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_wallet() {
        let wallet = Wallet::generate();
        let pubkey = wallet.public_key();
        assert_eq!(pubkey.serialize().len(), 33);
    }

    #[test]
    fn test_wallet_roundtrip() {
        let wallet = Wallet::generate();
        let hex = hex::encode(wallet.secret_key().secret_bytes());
        let restored = Wallet::from_hex(&hex).unwrap();
        assert_eq!(
            wallet.public_key().serialize(),
            restored.public_key().serialize()
        );
    }

    #[test]
    fn test_ehash_pubkey() {
        let wallet = Wallet::generate();
        let ehash_pubkey = wallet.ehash_pubkey();
        assert!(ehash_pubkey.as_bytes()[0] == 0x02 || ehash_pubkey.as_bytes()[0] == 0x03);
    }

    #[test]
    fn test_hpub_format() {
        let wallet = Wallet::generate();
        let hpub = wallet.public_key_hpub();
        assert!(hpub.starts_with("hpub1"));
    }

    #[test]
    fn test_schnorr_sign() {
        let wallet = Wallet::generate();
        let message = [0u8; 32];
        let sig = wallet.sign_schnorr(&message);
        assert_eq!(sig.len(), 128); // 64 bytes = 128 hex chars
    }

    #[test]
    fn save_refuses_to_replace_an_existing_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallet.json");
        let first = Wallet::generate();
        save_wallet_to(&first, &path).unwrap();
        let before = fs::read(&path).unwrap();

        let err = save_wallet_to(&Wallet::generate(), &path).unwrap_err();
        let io = err.downcast_ref::<std::io::Error>().expect("io error");
        assert_eq!(io.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[cfg(unix)]
    #[test]
    fn saved_wallet_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallet.json");
        save_wallet_to(&Wallet::generate(), &path).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        save_wallet_to_overwrite(&Wallet::generate(), &path).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn overwrite_keeps_the_old_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallet.json");
        let old = Wallet::generate();
        save_wallet_to(&old, &path).unwrap();
        let before = fs::read(&path).unwrap();
        save_wallet_to_overwrite(&Wallet::generate(), &path).unwrap();
        let backup = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .find(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("wallet.json.replaced-")
            })
            .expect("backup");
        assert_eq!(fs::read(backup.path()).unwrap(), before);
    }

    #[test]
    fn checked_load_distinguishes_missing_from_corrupt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallet.json");
        assert!(matches!(
            load_wallet_checked(&path),
            Err(WalletLoadError::NotFound)
        ));

        fs::write(&path, b"{\"secret_key\": \"zz").unwrap();
        assert!(matches!(
            load_wallet_checked(&path),
            Err(WalletLoadError::Unreadable(_))
        ));

        let backup = quarantine_wallet(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(fs::read(backup).unwrap(), b"{\"secret_key\": \"zz");

        let w = Wallet::generate();
        save_wallet_to(&w, &path).unwrap();
        let loaded = load_wallet_checked(&path).unwrap();
        assert_eq!(loaded.public_key(), w.public_key());
    }
}
