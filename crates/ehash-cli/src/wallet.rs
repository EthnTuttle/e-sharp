//! Wallet key management for ehash-cli.
//!
//! Handles generation, storage, and signing with secp256k1 keypairs.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use bitcoin::secp256k1::{self, Keypair, PublicKey, Secp256k1, SecretKey};
use cashu::nuts::SecretKey as CashuSecretKey;
use ehash_core::EhashPubkey;
use serde::{Deserialize, Serialize};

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

/// Checks if a wallet exists at the default path.
pub fn wallet_exists() -> Result<bool> {
    Ok(wallet_path()?.exists())
}

/// Checks if a wallet exists at the specified path.
pub fn wallet_exists_at(path: &std::path::Path) -> bool {
    path.exists()
}

/// Saves a wallet to the default path.
pub fn save_wallet(wallet: &Wallet) -> Result<()> {
    let dir = config_dir()?;
    fs::create_dir_all(&dir).context("Failed to create config directory")?;
    save_wallet_to(wallet, &wallet_path()?)
}

/// Saves a wallet to the specified path.
pub fn save_wallet_to(wallet: &Wallet, path: &std::path::Path) -> Result<()> {
    // Ensure parent directory exists
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).context("Failed to create wallet directory")?;
    }

    let data = wallet.to_wallet_data();
    let json = serde_json::to_string_pretty(&data)?;

    // Write with restrictive permissions (0600)
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        std::io::Write::write_all(&mut file, json.as_bytes())?;
    }
    #[cfg(not(unix))]
    {
        fs::write(path, json)?;
    }

    Ok(())
}

/// Loads a wallet from the default path.
pub fn load_wallet() -> Result<Wallet> {
    load_wallet_from(&wallet_path()?)
}

/// Loads a wallet from the specified path.
pub fn load_wallet_from(path: &std::path::Path) -> Result<Wallet> {
    let json = fs::read_to_string(path).context("Failed to read wallet file")?;
    let data: WalletData = serde_json::from_str(&json).context("Invalid wallet file format")?;
    Wallet::from_wallet_data(&data)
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
}
