//! Send functionality for ehash-cli.
//!
//! Creates Cashu tokens from stored proofs for transfer to another wallet.
//! If exact denomination match isn't available, performs a swap at the mint
//! to get the correct denominations.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use cashu::amount::SplitTarget;
use cashu::dhke::construct_proofs;
use cashu::mint_url::MintUrl;
use cashu::nuts::nut00::{PreMintSecrets, Proof, Token};
use cashu::nuts::nut01::Keys;
use cashu::nuts::nut02::Id as KeysetId;
use cashu::nuts::nut03::{SwapRequest, SwapResponse};
use cashu::nuts::CurrencyUnit;
use cashu::{Amount, PublicKey};
use reqwest::Client;
use tracing::{debug, info};

use crate::journal::{OutgoingToken, PendingKind, PendingOutputs};
use crate::mint::{token_store_path, KeysResponse, KeysetsResponse, StoredProof, TokenStore};

/// Execute the send command.
pub async fn execute(
    wallet_path: &Path,
    amount: u64,
    memo: Option<String>,
    mint_url_override: Option<&str>,
) -> Result<String> {
    // Load token store
    let store_path = token_store_path(wallet_path);
    let store = TokenStore::load(&store_path)?;

    let balance = store.balance();
    if balance < amount {
        anyhow::bail!(
            "Insufficient balance: have {} ehash, need {} ehash",
            balance,
            amount
        );
    }

    // Determine mint URL
    let mint_url = if let Some(url) = mint_url_override {
        url.to_string()
    } else {
        // Use the first mint we have proofs for
        store
            .proofs
            .first()
            .map(|p| p.mint_url.clone())
            .context("No proofs in wallet")?
    };

    // Filter proofs for this mint
    let mint_proofs: Vec<&StoredProof> = store
        .proofs
        .iter()
        .filter(|p| p.mint_url == mint_url)
        .collect();

    let mint_balance: u64 = mint_proofs.iter().map(|p| p.amount).sum();
    if mint_balance < amount {
        anyhow::bail!(
            "Insufficient balance at {}: have {} ehash, need {} ehash",
            mint_url,
            mint_balance,
            amount
        );
    }

    // Try to select exact proofs first
    let (selected, selected_total) = select_proofs_greedy(&mint_proofs, amount);

    let client = Client::new();
    let base_url = mint_url.trim_end_matches('/');

    // Get keyset info
    let keyset_id = get_ehash_keyset_id(&client, base_url).await?;
    let keys = get_keyset_keys(&client, base_url, &keyset_id).await?;

    // Convert selected proofs to Cashu proofs
    let selected_cashu_proofs = stored_proofs_to_cashu(&selected)?;

    // If we have exact match, use directly; otherwise swap to get correct denominations
    let secrets_to_remove: Vec<String> = selected.iter().map(|p| p.secret.clone()).collect();
    let (send_proofs, change_proofs, pending_id) = if selected_total == amount {
        info!("Exact match found, no swap needed");
        (selected_cashu_proofs, vec![], String::new())
    } else {
        info!(
            "Need to swap: selected {} ehash, sending {} ehash, change {} ehash",
            selected_total,
            amount,
            selected_total - amount
        );
        // Swap to split into send amount and change
        swap_for_send(
            &client,
            base_url,
            selected_cashu_proofs,
            amount,
            selected_total - amount,
            &keyset_id,
            &keys,
            &store_path,
            &mint_url,
            secrets_to_remove.clone(),
        )
        .await?
    };

    // Create the token
    let token = Token::new(
        parse_mint_url(&mint_url)?,
        send_proofs.clone(),
        memo,
        CurrencyUnit::Custom("ehash".into()),
    );

    // Spend the inputs, keep the change and record the token, in one
    // atomic write that also clears the swap's journal entry.
    let token_str = token.to_string();
    let change_stored: Vec<StoredProof> = change_proofs
        .iter()
        .map(|p| StoredProof::from_proof(p, &mint_url))
        .collect();
    if let Err(e) = TokenStore::commit_pending(
        &store_path,
        &pending_id,
        change_stored,
        &secrets_to_remove,
        Some(OutgoingToken::new(token_str.clone(), amount, "send")),
    ) {
        // The inputs are spent: never drop the token. The change stays
        // journaled and is recovered on the next mint.
        eprintln!("Warning: failed to save the token store: {:#}", e);
        eprintln!("Your token (copy it now):\n{}", token_str);
        return Err(e.context("Token created but the wallet could not be saved"));
    }

    info!(
        "Created token for {} ehash ({} proofs)",
        amount,
        send_proofs.len()
    );

    Ok(token_str)
}

/// Select proofs using greedy algorithm (largest first).
/// Returns (selected proofs, total amount).
fn select_proofs_greedy(proofs: &[&StoredProof], target: u64) -> (Vec<StoredProof>, u64) {
    let mut sorted: Vec<&StoredProof> = proofs.to_vec();
    sorted.sort_by(|a, b| b.amount.cmp(&a.amount)); // Descending

    let mut selected = Vec::new();
    let mut total = 0u64;

    for proof in sorted {
        if total >= target {
            break;
        }
        selected.push((*proof).clone());
        total += proof.amount;
    }

    (selected, total)
}

/// Convert StoredProofs to Cashu Proofs.
fn stored_proofs_to_cashu(proofs: &[StoredProof]) -> Result<Vec<Proof>> {
    proofs
        .iter()
        .map(|p| {
            Ok(Proof {
                amount: Amount::from(p.amount),
                keyset_id: p.keyset_id.parse().context("Invalid keyset ID")?,
                secret: p.secret.parse().context("Invalid secret")?,
                c: p.c.parse().context("Invalid C value")?,
                witness: None,
                dleq: None,
                p2pk_e: None,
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

/// Swap proofs to get exact send amount and change.
#[allow(clippy::too_many_arguments)]
async fn swap_for_send(
    client: &Client,
    base_url: &str,
    input_proofs: Vec<Proof>,
    send_amount: u64,
    change_amount: u64,
    keyset_id: &KeysetId,
    keys: &Keys,
    store_path: &Path,
    mint_url: &str,
    input_secrets: Vec<String>,
) -> Result<(Vec<Proof>, Vec<Proof>, String)> {
    let total = send_amount + change_amount;

    // Generate outputs for both send and change amounts
    let fee_and_amounts = (0u64, (0..32).map(|x| 2u64.pow(x)).collect::<Vec<_>>()).into();

    let send_pre_mint = PreMintSecrets::random(
        *keyset_id,
        Amount::from(send_amount),
        &SplitTarget::None,
        &fee_and_amounts,
    )
    .context("Failed to generate send PreMintSecrets")?;

    let change_pre_mint = if change_amount > 0 {
        Some(
            PreMintSecrets::random(
                *keyset_id,
                Amount::from(change_amount),
                &SplitTarget::None,
                &fee_and_amounts,
            )
            .context("Failed to generate change PreMintSecrets")?,
        )
    } else {
        None
    };

    // Combine outputs
    let mut all_outputs = send_pre_mint.blinded_messages();
    let send_output_count = all_outputs.len();

    if let Some(ref change) = change_pre_mint {
        all_outputs.extend(change.blinded_messages());
    }

    debug!(
        "Swap: {} inputs totaling {}, {} outputs ({} send + {} change)",
        input_proofs.len(),
        total,
        all_outputs.len(),
        send_output_count,
        all_outputs.len() - send_output_count
    );

    // Journal the outputs before the inputs can be spent.
    let premints: Vec<&PreMintSecrets> = std::iter::once(&send_pre_mint)
        .chain(change_pre_mint.as_ref())
        .collect();
    let entry = PendingOutputs::new(PendingKind::Send, None, mint_url, input_secrets, &premints);
    TokenStore::begin_pending(store_path, &entry)?;

    // Send swap request
    let request = SwapRequest::new(input_proofs, all_outputs);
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

    // Split signatures into send and change
    let send_sigs: Vec<_> = swap_response
        .signatures
        .iter()
        .take(send_output_count)
        .cloned()
        .collect();
    let change_sigs: Vec<_> = swap_response
        .signatures
        .iter()
        .skip(send_output_count)
        .cloned()
        .collect();

    // Construct send proofs
    let send_proofs =
        construct_proofs(send_sigs, send_pre_mint.rs(), send_pre_mint.secrets(), keys)
            .context("Failed to construct send proofs")?;

    // Construct change proofs
    let change_proofs = if let Some(change) = change_pre_mint {
        construct_proofs(change_sigs, change.rs(), change.secrets(), keys)
            .context("Failed to construct change proofs")?
    } else {
        vec![]
    };

    info!(
        "Swap complete: {} send proofs, {} change proofs",
        send_proofs.len(),
        change_proofs.len()
    );

    Ok((send_proofs, change_proofs, entry.id))
}

use std::str::FromStr;

/// Helper to parse MintUrl from string.
fn parse_mint_url(s: &str) -> Result<MintUrl> {
    MintUrl::from_str(s).context("Invalid mint URL")
}
