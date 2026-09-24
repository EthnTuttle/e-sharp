//! Cashu token minting (redemption) for ehash-cli.
//!
//! Implements the flow to redeem PAID quotes for ecash tokens:
//! 1. Generate blinded messages (PreMintSecrets)
//! 2. Send mint request to mint
//! 3. Receive blind signatures
//! 4. Unblind to get proofs (tokens)

use std::collections::{BTreeMap, HashMap};

use anyhow::{Context, Result};
use cashu::amount::SplitTarget;
use cashu::dhke::construct_proofs;
use cashu::nuts::nut00::{PreMintSecrets, Proof};
use cashu::nuts::nut01::Keys;
use cashu::nuts::nut02::Id as KeysetId;
use cashu::nuts::nut04::{MintRequest, MintResponse};
use cashu::{Amount, PublicKey};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tracing::{debug, info};

use crate::client::Quote;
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
}

impl TokenStore {
    /// Load from a file path.
    pub fn load(path: &std::path::Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let json = std::fs::read_to_string(path).context("Failed to read token store")?;
        serde_json::from_str(&json).context("Invalid token store format")
    }

    /// Save to a file path.
    pub fn save(&self, path: &std::path::Path) -> Result<()> {
        // Ensure parent directory exists
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    /// Add proofs to the store.
    pub fn add_proofs(&mut self, proofs: Vec<StoredProof>) {
        self.proofs.extend(proofs);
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

    /// Get active keyset ID for ehash unit.
    pub async fn get_ehash_keyset_id(&self) -> Result<KeysetId> {
        let url = format!("{}/v1/keysets", self.base_url);
        let response: KeysetsResponse = self
            .client
            .get(&url)
            .send()
            .await?
            .json()
            .await
            .context("Failed to parse keysets response")?;

        // Find active ehash keyset
        let keyset = response
            .keysets
            .iter()
            .find(|k| k.unit == "ehash" && k.active)
            .context("No active ehash keyset found")?;

        keyset.id.parse().context("Invalid keyset ID")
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
    pub async fn mint_tokens(
        &self,
        quote: &Quote,
        keyset_id: KeysetId,
        keys: &Keys,
        wallet: &Wallet,
    ) -> Result<Vec<Proof>> {
        info!(
            quote_id = %quote.quote,
            amount = quote.amount,
            "Minting tokens from quote"
        );

        // Generate blinded messages for the quote amount using CDK's PreMintSecrets
        let amount = Amount::from(quote.amount);
        // FeeAndAmounts: (fee=0, denominations=powers of 2 up to 2^31)
        let fee_and_amounts = (0u64, (0..32).map(|x| 2u64.pow(x)).collect::<Vec<_>>()).into();
        let pre_mint = PreMintSecrets::random(keyset_id, amount, &SplitTarget::None, &fee_and_amounts)
            .context("Failed to generate PreMintSecrets")?;

        debug!(
            "Generated {} blinded messages",
            pre_mint.len()
        );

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
            anyhow::bail!("Mint request failed ({}): {}", status, body);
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

        Ok(proofs.into())
    }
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
}
