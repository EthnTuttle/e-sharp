//! Receive functionality for ehash-cli.
//!
//! Parses Cashu tokens and swaps them at the mint to prevent double-spending,
//! then stores the fresh proofs in the wallet. Only proofs on their unit's
//! active keyset can be swapped (the mint refuses the rest); those are
//! checked with NUT-07 and stored as received.

use std::path::Path;
use std::str::FromStr;

use anyhow::{Context, Result};
use cashu::amount::SplitTarget;
use cashu::dhke::construct_proofs;
use cashu::nuts::nut00::{PreMintSecrets, Proof, Token};
use cashu::nuts::nut01::Keys;
use cashu::nuts::nut02::Id as KeysetId;
use cashu::nuts::nut03::{SwapRequest, SwapResponse};
use cashu::nuts::{CheckStateRequest, CheckStateResponse, State};
use cashu::Amount;
use reqwest::Client;
use tracing::{debug, info, warn};

use crate::journal::{PendingKind, PendingOutputs};
use crate::mint::{token_store_path, StoredProof, TokenStore};
use crate::send::get_keyset_keys;
use crate::units::{ehash_unit_kind, KeysetDirectory};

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

    // Extract proofs from token - we need the mint's keysets for this
    let client = Client::new();
    let directory = KeysetDirectory::fetch(&client, base_url).await?;

    let proofs = token
        .proofs(&directory.keyset_infos())
        .context("Failed to extract proofs from token")?;

    debug!("Token contains {} proofs", proofs.len());

    // Every proof must be on a keyset of an ehash unit this mint lists.
    for p in &proofs {
        let id = p.keyset_id.to_string();
        let unit = directory
            .unit_of(&id)
            .with_context(|| format!("Token proof on keyset {} the mint does not list", id))?;
        if ehash_unit_kind(unit).is_none() {
            anyhow::bail!(
                "Token proof on keyset {} is in unit {}, not ehash",
                id,
                unit
            );
        }
    }

    // Proofs on their unit's active keyset are swapped onto it, grouped by
    // keyset (one swap per unit). The rest cannot be swapped.
    let mut swap_groups: Vec<(KeysetId, Vec<Proof>)> = Vec::new();
    let mut unswappable: Vec<Proof> = Vec::new();
    for p in proofs {
        if directory.is_swappable(&p.keyset_id.to_string()) {
            match swap_groups.iter_mut().find(|(id, _)| *id == p.keyset_id) {
                Some((_, group)) => group.push(p),
                None => swap_groups.push((p.keyset_id, vec![p])),
            }
        } else {
            unswappable.push(p);
        }
    }

    let store_path = token_store_path(wallet_path);
    TokenStore::load(&store_path)?;

    // Check the unswappable proofs first, so a spent token is refused
    // before anything is swapped.
    if !unswappable.is_empty() {
        check_unspent(&client, base_url, &unswappable).await?;
    }

    // Swap to prevent double-spend and get fresh proofs. The new outputs
    // are journaled first, then stored in the same write that clears the
    // journal entry.
    let mut received = 0u64;
    for (keyset_id, group) in swap_groups {
        let group_amount: u64 = group.iter().map(|p| u64::from(p.amount)).sum();
        let keys = get_keyset_keys(&client, base_url, &keyset_id).await?;
        let (fresh_proofs, pending_id) = swap_proofs(
            &client,
            base_url,
            group,
            group_amount,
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
        received += group_amount;
    }

    if !unswappable.is_empty() {
        let unswapped_amount: u64 = unswappable.iter().map(|p| u64::from(p.amount)).sum();
        let stored: Vec<StoredProof> = unswappable
            .iter()
            .map(|p| StoredProof::from_proof(p, &mint_url_str))
            .collect();
        TokenStore::with_locked(&store_path, |s| {
            s.add_proofs(stored);
            Ok(())
        })
        .context("Failed to save the received proofs")?;
        received += unswapped_amount;
        warn!(
            "{} ehash is on inactive keysets and was stored unswapped; \
             the sender can still spend it until you melt it",
            unswapped_amount
        );
        eprintln!(
            "Warning: {} ehash was received on inactive keysets and could not be swapped. \
             It is unspent now, but the sender can still spend it; melt it soon.",
            unswapped_amount
        );
    }

    info!("Received {} ehash", received);

    Ok(received)
}

/// Fails unless every proof is unspent (NUT-07).
async fn check_unspent(client: &Client, base_url: &str, proofs: &[Proof]) -> Result<()> {
    let ys = proofs
        .iter()
        .map(|p| p.y().context("Invalid proof secret"))
        .collect::<Result<Vec<_>>>()?;
    let url = format!("{}/v1/checkstate", base_url);
    let response = client
        .post(&url)
        .json(&CheckStateRequest { ys: ys.clone() })
        .send()
        .await
        .context("Failed to send checkstate request")?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        anyhow::bail!("Checkstate request failed ({}): {}", status, body);
    }
    let resp: CheckStateResponse = response
        .json()
        .await
        .context("Failed to parse checkstate response")?;
    for y in &ys {
        match resp.states.iter().find(|s| s.y == *y).map(|s| s.state) {
            Some(State::Unspent) => {}
            Some(state) => anyhow::bail!("Token already used: a proof is {}", state),
            None => anyhow::bail!("Mint did not report the state of every proof"),
        }
    }
    Ok(())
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
