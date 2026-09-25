//! Receive functionality for ehash-cli.
//!
//! Parses Cashu tokens and swaps them at the mint to prevent double-spending,
//! then stores the fresh proofs in the wallet.

use std::collections::BTreeMap;
use std::path::Path;
use std::str::FromStr;

use anyhow::{Context, Result};
use cashu::amount::SplitTarget;
use cashu::dhke::construct_proofs;
use cashu::nuts::nut00::{PreMintSecrets, Proof, Token};
use cashu::nuts::nut01::Keys;
use cashu::nuts::nut02::Id as KeysetId;
use cashu::nuts::nut03::{SwapRequest, SwapResponse};
use cashu::{Amount, PublicKey};
use reqwest::Client;
use tracing::{debug, info};

use crate::journal::{PendingKind, PendingOutputs};
use crate::mint::{token_store_path, KeysResponse, KeysetsResponse, StoredProof, TokenStore};

/// Execute the receive command.
pub async fn execute(wallet_path: &Path, token_str: &str) -> Result<u64> {
    // Parse the token
    let token = Token::from_str(token_str).context("Invalid Cashu token")?;

    // Get mint URL from token
    let mint_url = token.mint_url().context("Token missing mint URL")?;
    let mint_url_str = mint_url.to_string();
    let base_url = mint_url_str.trim_end_matches('/');

    // Get token value
    let token_value = token.value().context("Failed to calculate token value")?;
    let amount: u64 = token_value.into();

    info!("Receiving token: {} ehash from {}", amount, base_url);

    // Extract proofs from token - we need keysets info for this
    // First get keyset info from mint
    let client = Client::new();
    let keysets_info = get_keysets_info(&client, base_url).await?;

    let proofs = token
        .proofs(&keysets_info)
        .context("Failed to extract proofs from token")?;

    debug!("Token contains {} proofs", proofs.len());

    // Get current keyset
    let keyset_id = get_ehash_keyset_id(&client, base_url).await?;
    let keys = get_keyset_keys(&client, base_url, &keyset_id).await?;

    // Always swap to prevent double-spend and get fresh proofs. The new
    // outputs are journaled first, then stored in the same write that
    // clears the journal entry.
    let store_path = token_store_path(wallet_path);
    TokenStore::load(&store_path)?;
    let (fresh_proofs, pending_id) = swap_proofs(
        &client,
        base_url,
        proofs,
        amount,
        &keyset_id,
        &keys,
        &store_path,
        &mint_url_str,
    )
    .await?;

    let stored_proofs: Vec<StoredProof> = fresh_proofs
        .iter()
        .map(|p| StoredProof::from_proof(p, &mint_url_str))
        .collect();
    TokenStore::commit_pending(&store_path, &pending_id, stored_proofs, &[], None)
        .context("Received, but failed to save the proofs (they stay recoverable)")?;

    info!("Received {} ehash ({} proofs)", amount, fresh_proofs.len());

    Ok(amount)
}

/// Get keysets info from mint (for proof extraction).
async fn get_keysets_info(client: &Client, base_url: &str) -> Result<Vec<cashu::KeySetInfo>> {
    let url = format!("{}/v1/keysets", base_url);
    let response: KeysetsResponse = client
        .get(&url)
        .send()
        .await?
        .json()
        .await
        .context("Failed to parse keysets response")?;

    // Convert to cashu::KeySetInfo
    response
        .keysets
        .iter()
        .map(|k| {
            Ok(cashu::KeySetInfo {
                id: k.id.parse().context("Invalid keyset ID")?,
                unit: cashu::nuts::CurrencyUnit::Custom("ehash".into()),
                active: k.active,
                input_fee_ppk: 0,
                final_expiry: None,
            })
        })
        .collect()
}

/// Get active ehash keyset ID.
async fn get_ehash_keyset_id(client: &Client, base_url: &str) -> Result<KeysetId> {
    let url = format!("{}/v1/keysets", base_url);
    let response: KeysetsResponse = client
        .get(&url)
        .send()
        .await?
        .json()
        .await
        .context("Failed to parse keysets response")?;

    let keyset = response
        .keysets
        .iter()
        .find(|k| k.unit == "ehash" && k.active)
        .context("No active ehash keyset found")?;

    keyset.id.parse().context("Invalid keyset ID")
}

/// Get keys for a keyset.
async fn get_keyset_keys(client: &Client, base_url: &str, keyset_id: &KeysetId) -> Result<Keys> {
    let url = format!("{}/v1/keys/{}", base_url, keyset_id);
    let response: KeysResponse = client
        .get(&url)
        .send()
        .await?
        .json()
        .await
        .context("Failed to parse keys response")?;

    let keyset = response
        .keysets
        .iter()
        .find(|k| k.id == keyset_id.to_string())
        .context("Keyset not found in response")?;

    let mut keys = BTreeMap::new();
    for (amount_str, pubkey_hex) in &keyset.keys {
        let amount: u64 = amount_str.parse().context("Invalid amount in keys")?;
        let pubkey: PublicKey = pubkey_hex.parse().context("Invalid pubkey in keys")?;
        keys.insert(Amount::from(amount), pubkey);
    }

    Ok(Keys::new(keys))
}

/// Swap proofs at the mint to get fresh signatures.
/// This is critical to prevent double-spending - the original proofs become
/// invalid after the swap, and only the receiver has the new valid proofs.
#[allow(clippy::too_many_arguments)]
async fn swap_proofs(
    client: &Client,
    base_url: &str,
    input_proofs: Vec<Proof>,
    amount: u64,
    keyset_id: &KeysetId,
    keys: &Keys,
    store_path: &Path,
    mint_url: &str,
) -> Result<(Vec<Proof>, String)> {
    // Generate outputs for the same amount
    let fee_and_amounts = (0u64, (0..32).map(|x| 2u64.pow(x)).collect::<Vec<_>>()).into();

    let pre_mint = PreMintSecrets::random(
        *keyset_id,
        Amount::from(amount),
        &SplitTarget::None,
        &fee_and_amounts,
    )
    .context("Failed to generate PreMintSecrets")?;

    let outputs = pre_mint.blinded_messages();

    debug!(
        "Swap: {} input proofs, {} output blinded messages",
        input_proofs.len(),
        outputs.len()
    );

    let entry = PendingOutputs::new(PendingKind::Swap, None, mint_url, vec![], &[&pre_mint]);
    TokenStore::begin_pending(store_path, &entry)?;

    // Send swap request
    let request = SwapRequest::new(input_proofs, outputs);
    let url = format!("{}/v1/swap", base_url);

    let response = client
        .post(&url)
        .json(&request)
        .send()
        .await
        .context("Failed to send swap request")?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        if status.is_client_error() {
            TokenStore::drop_pending(store_path, &entry.id)?;
        }
        anyhow::bail!("Swap request failed ({}): {}", status, body);
    }

    let swap_response: SwapResponse = response
        .json()
        .await
        .context("Failed to parse swap response")?;

    // Construct proofs from signatures
    let proofs = construct_proofs(
        swap_response.signatures,
        pre_mint.rs(),
        pre_mint.secrets(),
        keys,
    )
    .context("Failed to construct proofs")?;

    info!(
        "Swap complete: received {} fresh proofs totaling {} ehash",
        proofs.len(),
        proofs.iter().map(|p| u64::from(p.amount)).sum::<u64>()
    );

    Ok((proofs, entry.id))
}
