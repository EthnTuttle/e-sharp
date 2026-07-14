//! Background swap of unswapped proofs at the mint for freshness.
//!
//! After harvesting tokens from the forge, proofs should be swapped at the mint
//! to prevent double-spend and ensure the mobile has fresh, independently-valid proofs.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;

use cashu::amount::SplitTarget;
use cashu::dhke::construct_proofs;
use cashu::nuts::nut00::{PreMintSecrets, Proof};
use cashu::nuts::nut01::Keys;
use cashu::nuts::nut02::Id as KeysetId;
use cashu::nuts::nut03::SwapRequest;
use cashu::{Amount, PublicKey};
use tokio::io::AsyncBufReadExt;
use tracing::{debug, info};

use crate::error::Error;
use crate::mint_connection::MintConnection;
use crate::proof_store::{ProofStore, StoredProof};

/// Result of swapping pending proofs.
#[derive(Debug, Clone, uniffi::Record)]
pub struct SwapResult {
    /// Number of proofs successfully swapped.
    pub swapped_count: u32,
    /// Total amount of ehash swapped.
    pub total_amount: u64,
}

/// Swap all unswapped proofs at the mint for fresh signatures.
///
/// This prevents double-spend by exchanging harvested proofs for new ones
/// that only the mobile wallet knows the secrets to.
#[uniffi::export]
pub fn swap_pending_proofs(
    mint_node_id: String,
    store_path: String,
) -> Result<SwapResult, Error> {
    crate::android_init::runtime().block_on(swap_pending_proofs_inner(mint_node_id, store_path))
}

async fn swap_pending_proofs_inner(
    mint_node_id: String,
    store_path: String,
) -> Result<SwapResult, Error> {
    let path = PathBuf::from(&store_path);
    let store = ProofStore::load(&path)?;

    // Find unswapped proofs
    let unswapped: Vec<&StoredProof> = store.proofs.iter().filter(|p| !p.swapped).collect();

    if unswapped.is_empty() {
        return Ok(SwapResult {
            swapped_count: 0,
            total_amount: 0,
        });
    }

    let total_amount: u64 = unswapped.iter().map(|p| p.amount).sum();
    let proof_count = unswapped.len();

    info!(
        "Swapping {} unswapped proofs totaling {} ehash",
        proof_count, total_amount
    );

    // Connect to mint
    let mut conn = MintConnection::new(mint_node_id);
    conn.connect().await?;

    // Get active keyset ID from mint
    let keyset_id = get_active_keyset_id(&conn).await?;

    // Get keys for this keyset
    let keys = get_keyset_keys(&conn, &keyset_id).await?;

    // Convert stored proofs to cashu Proof objects
    let input_proofs: Vec<Proof> = unswapped
        .iter()
        .map(|sp| stored_proof_to_cashu(sp))
        .collect::<Result<Vec<_>, _>>()?;

    // Generate fresh output blinded messages
    let amount = Amount::from(total_amount);
    let fee_and_amounts = (0u64, (0..32).map(|x| 2u64.pow(x)).collect::<Vec<_>>()).into();
    let pre_mint =
        PreMintSecrets::random(keyset_id, amount, &SplitTarget::None, &fee_and_amounts)
            .map_err(|e| Error::Wallet(format!("Failed to generate PreMintSecrets: {e}")))?;

    let outputs = pre_mint.blinded_messages();
    debug!(
        "Swap: {} input proofs, {} output blinded messages",
        input_proofs.len(),
        outputs.len()
    );

    // Build and send swap request
    let request = SwapRequest::new(input_proofs, outputs);
    let request_json = serde_json::to_value(&request)
        .map_err(|e| Error::Serialization(format!("Failed to serialize swap request: {e}")))?;

    let response = rpc_swap(&conn, request_json).await?;

    // Parse blind signatures from response
    let signatures = response
        .get("signatures")
        .ok_or_else(|| Error::Daemon("Missing 'signatures' in swap response".to_string()))?;
    let blind_sigs: Vec<cashu::nuts::nut00::BlindSignature> =
        serde_json::from_value(signatures.clone())
            .map_err(|e| Error::Serialization(format!("Failed to parse swap signatures: {e}")))?;

    // Construct fresh proofs from blind signatures
    let fresh_proofs = construct_proofs(blind_sigs, pre_mint.rs(), pre_mint.secrets(), &keys)
        .map_err(|e| Error::Wallet(format!("Failed to construct proofs: {e}")))?;

    info!(
        "Swap complete: received {} fresh proofs totaling {} ehash",
        fresh_proofs.len(),
        fresh_proofs.iter().map(|p| u64::from(p.amount)).sum::<u64>()
    );

    // Mark old proofs as swapped and add fresh ones
    let mut store = ProofStore::load(&path)?;
    let old_secrets: Vec<String> = unswapped.iter().map(|p| p.secret.clone()).collect();
    store.mark_swapped(&old_secrets);

    // Determine mint_url from old proofs (they all came from same mint)
    let mint_url = unswapped
        .first()
        .map(|p| p.mint_url.clone())
        .unwrap_or_default();

    // Add fresh proofs
    let fresh_stored: Vec<StoredProof> = fresh_proofs
        .iter()
        .map(|p| StoredProof {
            amount: u64::from(p.amount),
            keyset_id: p.keyset_id.to_string(),
            secret: p.secret.to_string(),
            c: p.c.to_string(),
            mint_url: mint_url.clone(),
            swapped: false,
        })
        .collect();
    store.add_proofs(fresh_stored);

    // Remove the old swapped proofs (they're spent now)
    store.proofs.retain(|p| !old_secrets.contains(&p.secret));

    store.save(&path)?;

    Ok(SwapResult {
        swapped_count: proof_count as u32,
        total_amount,
    })
}

/// Get the active ehash keyset ID from the mint.
async fn get_active_keyset_id(conn: &MintConnection) -> Result<KeysetId, Error> {
    let response = rpc_call(conn, "get_keysets", serde_json::json!({})).await?;

    let keysets = response
        .get("keysets")
        .and_then(|k| k.as_array())
        .ok_or_else(|| Error::Daemon("Missing 'keysets' in response".to_string()))?;

    for keyset in keysets {
        let unit = keyset.get("unit").and_then(|u| u.as_str()).unwrap_or("");
        let active = keyset.get("active").and_then(|a| a.as_bool()).unwrap_or(false);
        if unit == "ehash" && active {
            let id_str = keyset
                .get("id")
                .and_then(|i| i.as_str())
                .ok_or_else(|| Error::Daemon("Keyset missing 'id' field".to_string()))?;
            return id_str
                .parse()
                .map_err(|e| Error::Daemon(format!("Invalid keyset ID: {e}")));
        }
    }

    Err(Error::Daemon("No active ehash keyset found".to_string()))
}

/// Get keys for a specific keyset from the mint.
async fn get_keyset_keys(conn: &MintConnection, keyset_id: &KeysetId) -> Result<Keys, Error> {
    let response = rpc_call(
        conn,
        "get_keyset_keys",
        serde_json::json!({ "keyset_id": keyset_id.to_string() }),
    )
    .await?;

    // Response may have nested keysets array or direct keys map
    let keys_obj = if let Some(keysets) = response.get("keysets").and_then(|k| k.as_array()) {
        let ks_str = keyset_id.to_string();
        keysets
            .iter()
            .find(|k| k.get("id").and_then(|i| i.as_str()) == Some(&ks_str))
            .and_then(|k| k.get("keys"))
            .cloned()
            .ok_or_else(|| Error::Daemon("Keyset not found in keys response".to_string()))?
    } else if let Some(keys) = response.get("keys") {
        keys.clone()
    } else {
        return Err(Error::Daemon(
            "No keys found in get_keyset_keys response".to_string(),
        ));
    };

    let keys_map: BTreeMap<String, String> = serde_json::from_value(keys_obj)
        .map_err(|e| Error::Serialization(format!("Failed to parse keys map: {e}")))?;

    let mut cashu_keys = BTreeMap::new();
    for (amount_str, pubkey_hex) in &keys_map {
        let amount: u64 = amount_str
            .parse()
            .map_err(|e| Error::Daemon(format!("Invalid amount in keys: {e}")))?;
        let pubkey: PublicKey = pubkey_hex
            .parse()
            .map_err(|e| Error::Daemon(format!("Invalid pubkey in keys: {e}")))?;
        cashu_keys.insert(Amount::from(amount), pubkey);
    }

    Ok(Keys::new(cashu_keys))
}

/// Send a swap RPC to the mint and return the result object.
async fn rpc_swap(
    conn: &MintConnection,
    request_body: serde_json::Value,
) -> Result<serde_json::Value, Error> {
    let response = rpc_call(conn, "swap", request_body).await?;

    // The mint returns {"result": {signatures: [...]}} or the result directly
    if let Some(result) = response.get("result") {
        Ok(result.clone())
    } else {
        Ok(response)
    }
}

/// Low-level RPC call to the mint using the MintConnection.
///
/// Note: MintConnection has its own rpc_call but it's private. We use a
/// simplified approach: create a new connection per call (matches the
/// existing UniFFI free-function pattern in mint_connection.rs).
async fn rpc_call(
    conn: &MintConnection,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, Error> {
    // We need to access the underlying rpc functionality. Since MintConnection's
    // rpc_call is not public, we reuse the same connection pattern.
    // The cleanest approach: use a dedicated IrohClient connection for each RPC call.
    let client = ehash_iroh::IrohClient::new()
        .await
        .map_err(|e| Error::Connection(format!("Failed to create IrohClient for swap: {e}")))?;

    let endpoint_id: iroh::EndpointId = conn
        .node_id()
        .parse()
        .map_err(|e| Error::Connection(format!("Invalid mint node_id: {e}")))?;

    let iroh_conn = client
        .connect(endpoint_id)
        .await
        .map_err(|e| Error::Daemon(format!("Iroh connection to mint failed: {e}")))?;

    let (mut send, recv) = iroh_conn
        .open_bi()
        .await
        .map_err(|e| Error::Daemon(format!("Failed to open bidi stream to mint: {e}")))?;

    let request = serde_json::json!({
        "method": method,
        "params": params,
    });
    let mut bytes = serde_json::to_vec(&request)
        .map_err(|e| Error::Serialization(e.to_string()))?;
    bytes.push(b'\n');

    send.write_all(&bytes)
        .await
        .map_err(|e| Error::Daemon(format!("Failed to write request to mint: {e}")))?;
    send.finish()
        .map_err(|e| Error::Daemon(format!("Failed to finish send stream: {e}")))?;

    let mut reader = tokio::io::BufReader::new(recv);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .await
        .map_err(|e| Error::Daemon(format!("Failed to read response from mint: {e}")))?;

    if line.is_empty() {
        return Err(Error::Daemon("Empty response from mint".to_string()));
    }

    let response: serde_json::Value = serde_json::from_str(line.trim())?;

    // Check for errors
    if let Some(detail) = response.get("detail") {
        let code = response.get("code").and_then(|c| c.as_u64()).unwrap_or(0);
        return Err(Error::Daemon(format!("Mint error ({}): {}", code, detail)));
    }
    if let Some(err) = response.get("error") {
        return Err(Error::Daemon(format!("Mint RPC error: {}", err)));
    }

    Ok(response)
}

/// Convert a StoredProof to a cashu Proof.
fn stored_proof_to_cashu(stored: &StoredProof) -> Result<Proof, Error> {
    let amount = Amount::from(stored.amount);
    let keyset_id: KeysetId = stored
        .keyset_id
        .parse()
        .map_err(|e| Error::Wallet(format!("Invalid keyset_id '{}': {e}", stored.keyset_id)))?;
    let secret = cashu::secret::Secret::from_str(&stored.secret)
        .map_err(|e| Error::Wallet(format!("Invalid secret: {e}")))?;
    let c: PublicKey = stored
        .c
        .parse()
        .map_err(|e| Error::Wallet(format!("Invalid C value '{}': {e}", stored.c)))?;

    Ok(Proof::new(amount, keyset_id, secret, c))
}
