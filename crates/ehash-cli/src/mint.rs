//! Cashu token minting (redemption) for ehash-cli.
//!
//! Implements the flow to redeem PAID quotes for ecash tokens:
//! 1. Generate blinded messages (PreMintSecrets)
//! 2. Send mint request to mint
//! 3. Receive blind signatures
//! 4. Unblind to get proofs (tokens)

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use anyhow::{Context, Result};
use cashu::amount::SplitTarget;
use cashu::dhke::construct_proofs;
use cashu::nuts::nut00::{PreMintSecrets, Proof};
use cashu::nuts::nut01::Keys;
use cashu::nuts::nut02::Id as KeysetId;
use cashu::nuts::nut04::{MintRequest, MintResponse};
use cashu::nuts::nut09::{RestoreRequest, RestoreResponse};
use cashu::{Amount, PublicKey};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tracing::{debug, info};

use crate::client::Quote;
use crate::journal::{MintRejected, OutgoingToken, PendingKind, PendingOutputs, MAX_OUTGOING};
use crate::store_io;
use crate::units::KeysetDirectory;
use crate::wallet::Wallet;

/// A stored ecash proof (token).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredProof {
    /// Amount of the proof.
    pub amount: u64,
    /// Keyset ID.
    pub keyset_id: String,
    /// Secret (the actual secret string).
    pub secret: String,
    /// C value (hex encoded compressed pubkey).
    pub c: String,
    /// Mint URL this proof is from.
    pub mint_url: String,
}

impl StoredProof {
    /// Create from a Cashu Proof.
    pub fn from_proof(proof: &Proof, mint_url: &str) -> Self {
        Self {
            amount: proof.amount.into(),
            keyset_id: proof.keyset_id.to_string(),
            secret: proof.secret.to_string(),
            c: proof.c.to_string(),
            mint_url: mint_url.to_string(),
        }
    }
}

/// Wallet token storage.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TokenStore {
    /// All stored proofs.
    pub proofs: Vec<StoredProof>,
    /// Outputs sent to the mint whose proofs are not stored yet (see
    /// [`crate::journal`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending: Vec<PendingOutputs>,
    /// Recently created send/harvest tokens, kept for recovery.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outgoing: Vec<OutgoingToken>,
}

impl TokenStore {
    /// Load from a file path.
    ///
    /// A missing file is an empty store. Any other failure is an error that
    /// must not be treated as empty: saving over it would destroy every
    /// proof. An unparseable file is first copied to
    /// `tokens.json.corrupt-<ts>` and is never modified.
    pub fn load(path: &Path) -> Result<Self> {
        let json = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => {
                return Err(e).with_context(|| format!("Failed to read token store {:?}", path))
            }
        };
        match serde_json::from_slice(&json) {
            Ok(store) => Ok(store),
            Err(e) => {
                let backup = store_io::quarantine(path, "corrupt")
                    .map(|p| format!("backup at {:?}", p))
                    .unwrap_or_else(|be| format!("backup failed: {}", be));
                anyhow::bail!(
                    "Token store {:?} is unreadable ({}); refusing to overwrite it ({})",
                    path,
                    e,
                    backup
                )
            }
        }
    }

    /// Save to a file path atomically (temp file, fsync, rename).
    ///
    /// Prefer [`TokenStore::with_locked`] for read-modify-write: a plain
    /// load/save pair races other writers.
    pub fn save(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        store_io::atomic_write(path, json.as_bytes(), Some(0o600))
            .with_context(|| format!("Failed to write token store {:?}", path))
    }

    /// Runs `f` on the current store under an exclusive lock and saves the
    /// result atomically. Nothing is written if loading or `f` fails.
    pub fn with_locked<T>(path: &Path, f: impl FnOnce(&mut TokenStore) -> Result<T>) -> Result<T> {
        let _lock = store_io::StoreLock::acquire(path)
            .with_context(|| format!("Failed to lock token store {:?}", path))?;
        let mut store = Self::load(path)?;
        let out = f(&mut store)?;
        store.save(path)?;
        Ok(out)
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

    /// Get total balance.
    pub fn balance(&self) -> u64 {
        self.proofs.iter().map(|p| p.amount).sum()
    }

    /// Get balance by mint.
    pub fn balance_by_mint(&self) -> HashMap<String, u64> {
        let mut balances = HashMap::new();
        for proof in &self.proofs {
            *balances.entry(proof.mint_url.clone()).or_insert(0) += proof.amount;
        }
        balances
    }

    /// Remove proofs by their secrets.
    pub fn remove_proofs(&mut self, secrets: &[String]) {
        self.proofs.retain(|p| !secrets.contains(&p.secret));
    }

    /// Records a token handed out, keeping the most recent [`MAX_OUTGOING`].
    pub fn push_outgoing(&mut self, token: OutgoingToken) {
        self.outgoing.push(token);
        let excess = self.outgoing.len().saturating_sub(MAX_OUTGOING);
        self.outgoing.drain(..excess);
    }

    /// Journals `entry` on disk; call before sending its outputs to the mint.
    pub fn begin_pending(path: &Path, entry: &PendingOutputs) -> Result<()> {
        Self::with_locked(path, |s| {
            s.pending.push(entry.clone());
            Ok(())
        })
    }

    /// Stores the result of a journaled request in one atomic write: adds
    /// `add`, removes the `remove` secrets, records `outgoing` and clears the
    /// pending entry `id` (if recovery has not already done so).
    pub fn commit_pending(
        path: &Path,
        id: &str,
        add: Vec<StoredProof>,
        remove: &[String],
        outgoing: Option<OutgoingToken>,
    ) -> Result<TokenStore> {
        Self::with_locked(path, |s| {
            s.remove_proofs(remove);
            s.add_proofs(add);
            if let Some(token) = outgoing {
                s.push_outgoing(token);
            }
            s.pending.retain(|p| p.id != id);
            Ok(s.clone())
        })
    }

    /// Drops a pending entry whose outputs the mint did not sign.
    pub fn drop_pending(path: &Path, id: &str) -> Result<()> {
        Self::with_locked(path, |s| {
            s.pending.retain(|p| p.id != id);
            Ok(())
        })
    }

    /// Resolves a pending entry from a restore: `Some(proofs)` means the
    /// mint signed the outputs, so the proofs are stored and the entry's
    /// inputs (now spent) removed; `None` means it signed nothing.
    pub fn resolve_pending(path: &Path, id: &str, proofs: Option<Vec<StoredProof>>) -> Result<()> {
        Self::with_locked(path, |s| {
            let Some(pos) = s.pending.iter().position(|p| p.id == id) else {
                return Ok(());
            };
            let entry = s.pending.remove(pos);
            if let Some(proofs) = proofs {
                s.remove_proofs(&entry.inputs);
                s.add_proofs(proofs);
            }
            Ok(())
        })
    }
}

/// Returns the token store path relative to the wallet path.
/// E.g., wallet.json -> tokens.json
pub fn token_store_path(wallet_path: &std::path::Path) -> std::path::PathBuf {
    wallet_path.with_file_name("tokens.json")
}

/// Keyset info from mint.
#[derive(Debug, Clone, Deserialize)]
pub struct KeysetInfo {
    pub id: String,
    pub unit: String,
    pub active: bool,
    /// Final expiry (unix seconds); the legacy tombstone keyset has one.
    #[serde(default)]
    pub final_expiry: Option<u64>,
}

/// Keysets response.
#[derive(Debug, Clone, Deserialize)]
pub struct KeysetsResponse {
    pub keysets: Vec<KeysetInfo>,
}

/// Keys response (NUT-01).
#[derive(Debug, Clone, Deserialize)]
pub struct KeysResponse {
    pub keysets: Vec<KeysetKeys>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KeysetKeys {
    pub id: String,
    pub unit: String,
    pub keys: HashMap<String, String>,
}

/// Mint client for redeeming quotes.
pub struct MintRedeemer {
    client: Client,
    base_url: String,
}

impl MintRedeemer {
    /// Create a new mint redeemer.
    pub fn new(base_url: &str) -> Self {
        Self {
            client: Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
        }
    }

    /// Fetch the mint's keyset-to-unit map.
    pub async fn keyset_directory(&self) -> Result<KeysetDirectory> {
        KeysetDirectory::fetch(&self.client, &self.base_url).await
    }

    /// Active keyset of `unit` (the keyset a quote in `unit` is minted on).
    pub async fn active_keyset_for_unit(&self, unit: &str) -> Result<KeysetId> {
        self.keyset_directory()
            .await?
            .active_keyset(unit)
            .with_context(|| format!("No active keyset for unit {}", unit))
    }

    /// Get keys for a keyset.
    pub async fn get_keyset_keys(&self, keyset_id: &KeysetId) -> Result<Keys> {
        let url = format!("{}/v1/keys/{}", self.base_url, keyset_id);
        let response: KeysResponse = self
            .client
            .get(&url)
            .send()
            .await?
            .json()
            .await
            .context("Failed to parse keys response")?;

        // Find the keyset
        let keyset = response
            .keysets
            .iter()
            .find(|k| k.id == keyset_id.to_string())
            .context("Keyset not found in response")?;

        // Convert to Keys (must be BTreeMap)
        let mut keys = BTreeMap::new();
        for (amount_str, pubkey_hex) in &keyset.keys {
            let amount: u64 = amount_str.parse().context("Invalid amount in keys")?;
            let pubkey: PublicKey = pubkey_hex.parse().context("Invalid pubkey in keys")?;
            keys.insert(Amount::from(amount), pubkey);
        }

        Ok(Keys::new(keys))
    }

    /// Mint tokens from a paid quote.
    ///
    /// The wallet is required for NUT-20 signing - the mint request must be
    /// signed by the same key that was used when creating the quote.
    ///
    /// The outputs are not journaled: a crash after the mint signs loses
    /// the proofs. Wallets should use [`MintRedeemer::mint_tokens_journaled`].
    pub async fn mint_tokens(
        &self,
        quote: &Quote,
        keyset_id: KeysetId,
        keys: &Keys,
        wallet: &Wallet,
    ) -> Result<Vec<Proof>> {
        let pre_mint = premint_for_quote(quote, keyset_id)?;
        self.mint_with_premint(quote, &pre_mint, keys, wallet).await
    }

    /// Mints a quote and stores the proofs in `token_path`, journaling the
    /// outputs first so the proofs survive a crash or a failed save (see
    /// [`MintRedeemer::recover_pending`]).
    pub async fn mint_tokens_journaled(
        &self,
        quote: &Quote,
        keyset_id: KeysetId,
        keys: &Keys,
        wallet: &Wallet,
        token_path: &Path,
    ) -> Result<Vec<Proof>> {
        let pre_mint = premint_for_quote(quote, keyset_id)?;
        let entry = PendingOutputs::new(
            PendingKind::Mint,
            Some(quote.quote.clone()),
            &self.base_url,
            vec![],
            &[&pre_mint],
        );
        TokenStore::begin_pending(token_path, &entry)?;
        match self.mint_with_premint(quote, &pre_mint, keys, wallet).await {
            Ok(proofs) => {
                let stored = proofs
                    .iter()
                    .map(|p| StoredProof::from_proof(p, &self.base_url))
                    .collect();
                TokenStore::commit_pending(token_path, &entry.id, stored, &[], None)
                    .context("Minted, but failed to save the proofs (they stay recoverable)")?;
                Ok(proofs)
            }
            Err(e) => {
                if e.downcast_ref::<MintRejected>().is_some() {
                    TokenStore::drop_pending(token_path, &entry.id)?;
                }
                Err(e)
            }
        }
    }

    /// Sends a NUT-04 mint request for pre-generated outputs and unblinds
    /// the signatures. A rejection by the mint is a [`MintRejected`] error.
    pub async fn mint_with_premint(
        &self,
        quote: &Quote,
        pre_mint: &PreMintSecrets,
        keys: &Keys,
        wallet: &Wallet,
    ) -> Result<Vec<Proof>> {
        info!(
            quote_id = %quote.quote,
            amount = quote.amount,
            "Minting tokens from quote"
        );

        debug!("Generated {} blinded messages", pre_mint.len());

        // Build mint request
        let outputs = pre_mint.blinded_messages();

        let mut request = MintRequest {
            quote: quote.quote.clone(),
            outputs,
            signature: None,
        };

        // Sign the request with the wallet's secret key (NUT-20)
        request
            .sign(&wallet.cashu_secret_key())
            .context("Failed to sign mint request")?;

        // Send mint request
        let url = format!("{}/v1/mint/ehash", self.base_url);
        debug!("POST {}", url);

        let response = self
            .client
            .post(&url)
            .json(&request)
            .send()
            .await
            .context("Failed to send mint request")?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            let msg = format!("Mint request failed ({}): {}", status, body);
            if status.is_client_error() {
                return Err(MintRejected(msg).into());
            }
            anyhow::bail!(msg);
        }

        let mint_response: MintResponse = response
            .json()
            .await
            .context("Failed to parse mint response")?;

        debug!(
            "Received {} blind signatures",
            mint_response.signatures.len()
        );

        // Construct proofs by unblinding signatures using CDK's construct_proofs
        let proofs = construct_proofs(
            mint_response.signatures,
            pre_mint.rs(),
            pre_mint.secrets(),
            keys,
        )
        .context("Failed to construct proofs")?;

        info!(
            "Minted {} proofs totaling {} ehash",
            proofs.len(),
            proofs.iter().map(|p| u64::from(p.amount)).sum::<u64>()
        );

        Ok(proofs)
    }

    /// Asks the mint for the signatures on previously sent outputs (NUT-09).
    pub async fn restore(&self, request: &RestoreRequest) -> Result<RestoreResponse> {
        let url = format!("{}/v1/restore", self.base_url);
        let response = self
            .client
            .post(&url)
            .json(request)
            .send()
            .await
            .context("Failed to send restore request")?;
        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            anyhow::bail!("Restore request failed ({}): {}", status, body);
        }
        response
            .json()
            .await
            .context("Failed to parse restore response")
    }

    /// Recovers journaled outputs in `token_path` that were sent to this
    /// mint: signed ones become proofs, unsigned ones are dropped once
    /// older than [`crate::journal::PENDING_DROP_GRACE_SECS`].
    ///
    /// Returns the amount recovered.
    pub async fn recover_pending(&self, token_path: &Path) -> Result<u64> {
        let pending = TokenStore::load(token_path)?.pending;
        let mut recovered = 0u64;
        for entry in pending
            .iter()
            .filter(|e| e.mint_url.trim_end_matches('/') == self.base_url)
        {
            let response = self.restore(&entry.restore_request()?).await?;
            if response.signatures.is_empty() {
                if entry.age_secs() >= crate::journal::PENDING_DROP_GRACE_SECS {
                    TokenStore::resolve_pending(token_path, &entry.id, None)?;
                }
                continue;
            }
            let mut keys = HashMap::new();
            for id in PendingOutputs::signature_keysets(&response) {
                keys.insert(id, self.get_keyset_keys(&id).await?);
            }
            let proofs = entry.proofs_from_restore(&response, &keys)?;
            recovered += proofs.iter().map(|p| u64::from(p.amount)).sum::<u64>();
            let stored = proofs
                .iter()
                .map(|p| StoredProof::from_proof(p, &entry.mint_url))
                .collect();
            TokenStore::resolve_pending(token_path, &entry.id, Some(stored))?;
            info!(entry = %entry.id, kind = ?entry.kind, "Recovered journaled outputs");
        }
        Ok(recovered)
    }
}

/// Fresh random outputs for a quote's full amount.
pub fn premint_for_quote(quote: &Quote, keyset_id: KeysetId) -> Result<PreMintSecrets> {
    PreMintSecrets::random(
        keyset_id,
        Amount::from(quote.amount),
        &SplitTarget::None,
        &default_fee_and_amounts(),
    )
    .context("Failed to generate PreMintSecrets")
}

/// Zero-fee, power-of-two denominations up to 2^31 (the ehash keysets).
pub fn default_fee_and_amounts() -> cashu::amount::FeeAndAmounts {
    (0u64, (0..32).map(|x| 2u64.pow(x)).collect::<Vec<_>>()).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_token_store_default() {
        let store = TokenStore::default();
        assert_eq!(store.balance(), 0);
        assert!(store.proofs.is_empty());
    }

    #[test]
    fn test_token_store_path() {
        let wallet = std::path::Path::new("/tmp/test/wallet.json");
        let tokens = token_store_path(wallet);
        assert_eq!(tokens, std::path::PathBuf::from("/tmp/test/tokens.json"));
    }

    fn proof(secret: &str, amount: u64) -> StoredProof {
        StoredProof {
            amount,
            keyset_id: "00".into(),
            secret: secret.into(),
            c: "02".into(),
            mint_url: "m".into(),
        }
    }

    fn corrupt_backups(dir: &Path) -> Vec<std::path::PathBuf> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.to_string_lossy().contains("tokens.json.corrupt-"))
            .collect()
    }

    #[test]
    fn load_missing_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let store = TokenStore::load(&dir.path().join("tokens.json")).unwrap();
        assert!(store.proofs.is_empty());
    }

    #[test]
    fn load_truncated_or_garbage_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.json");
        for bad in [
            &b"{\"proofs\": [{\"amount\": 4"[..],
            b"\x00\x01garbage",
            b"",
        ] {
            std::fs::write(&path, bad).unwrap();
            assert!(TokenStore::load(&path).is_err(), "{:?} loaded", bad);
            assert_eq!(std::fs::read(&path).unwrap(), bad);
        }
        assert!(!corrupt_backups(dir.path()).is_empty());
    }

    #[test]
    fn with_locked_never_overwrites_a_corrupt_store() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.json");
        let bad = b"{\"proofs\": [{\"amount\": 64, \"secret\": \"s";
        std::fs::write(&path, bad).unwrap();

        let res = TokenStore::with_locked(&path, |s| {
            s.add_proofs(vec![proof("new", 1)]);
            Ok(())
        });

        assert!(res.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bad);
        let backups = corrupt_backups(dir.path());
        assert_eq!(backups.len(), 1);
        assert_eq!(std::fs::read(&backups[0]).unwrap(), bad);
    }

    #[test]
    fn concurrent_with_locked_loses_no_update() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.json");
        let threads: Vec<_> = (0..16)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for i in 0..50 {
                        TokenStore::with_locked(&path, |s| {
                            s.add_proofs(vec![proof(&format!("{t}-{i}"), 1)]);
                            Ok(())
                        })
                        .unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(TokenStore::load(&path).unwrap().proofs.len(), 800);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn lock_excludes_other_processes() {
        use std::time::{Duration, Instant};
        if std::process::Command::new("flock")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("flock(1) not available; skipping");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.json");
        let lock = store_io::lock_path(&path);
        let ready = dir.path().join("ready");
        // The child takes the same flock(2) lock fs2 uses and holds it.
        let mut child = std::process::Command::new("flock")
            .arg(&lock)
            .arg("sh")
            .arg("-c")
            .arg(format!("touch {}; sleep 1", ready.display()))
            .spawn()
            .unwrap();
        while !ready.exists() {
            std::thread::sleep(Duration::from_millis(10));
        }
        let start = Instant::now();
        TokenStore::with_locked(&path, |s| {
            s.add_proofs(vec![proof("a", 1)]);
            Ok(())
        })
        .unwrap();
        assert!(
            start.elapsed() >= Duration::from_millis(500),
            "with_locked did not wait for the other process"
        );
        child.wait().unwrap();
    }

    #[test]
    fn commit_and_resolve_pending() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.json");
        TokenStore::with_locked(&path, |s| {
            s.add_proofs(vec![proof("in", 8)]);
            Ok(())
        })
        .unwrap();
        let entry = PendingOutputs {
            id: "e1".into(),
            kind: PendingKind::Send,
            quote_id: None,
            mint_url: "m".into(),
            created_at: 0,
            inputs: vec!["in".into()],
            outputs: vec![],
        };
        TokenStore::begin_pending(&path, &entry).unwrap();
        assert_eq!(TokenStore::load(&path).unwrap().pending.len(), 1);

        // Recovery stores the outputs and removes the spent input.
        TokenStore::resolve_pending(&path, "e1", Some(vec![proof("out", 8)])).unwrap();
        let s = TokenStore::load(&path).unwrap();
        assert!(s.pending.is_empty());
        assert_eq!(s.proofs.len(), 1);
        assert_eq!(s.proofs[0].secret, "out");

        // A late commit of the same request adds nothing twice.
        let s = TokenStore::commit_pending(&path, "e1", vec![proof("out", 8)], &[], None).unwrap();
        assert_eq!(s.balance(), 8);
    }
}
