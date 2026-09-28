//! Background swap of unswapped proofs at the mint for freshness.
//!
//! After harvesting tokens from the forge, proofs should be swapped at the mint
//! to prevent double-spend and ensure the mobile has fresh, independently-valid proofs.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::str::FromStr;

use cashu::amount::SplitTarget;
use cashu::dhke::construct_proofs;
use cashu::nuts::nut00::{BlindedMessage, PreMintSecrets, Proof};
use cashu::nuts::nut01::Keys;
use cashu::nuts::nut02::Id as KeysetId;
use cashu::nuts::nut03::SwapRequest;
use cashu::nuts::nut09::{RestoreRequest, RestoreResponse};
use cashu::secret::Secret;
use cashu::{Amount, PublicKey, SecretKey};
use tokio::io::AsyncBufReadExt;
use tracing::{debug, info, warn};

use crate::error::Error;
use crate::mint_connection::MintConnection;
use crate::proof_store::{now_secs, PendingOutput, PendingSwap, ProofStore, StoredProof};
use crate::units::{KeysetDirectory, LocalUnitBalance};

/// Result of swapping pending proofs.
#[derive(Debug, Clone, uniffi::Record)]
pub struct SwapResult {
    /// Number of proofs successfully swapped.
    pub swapped_count: u32,
    /// Total amount of ehash swapped.
    pub total_amount: u64,
    /// Unswapped proofs left as they are because they are not on their
    /// unit's active keyset (the mint refuses to swap them), or their
    /// keyset is unknown to the mint.
    pub skipped_count: u32,
    /// Total amount of the skipped proofs.
    pub skipped_amount: u64,
}

impl SwapResult {
    fn empty() -> Self {
        Self {
            swapped_count: 0,
            total_amount: 0,
            skipped_count: 0,
            skipped_amount: 0,
        }
    }
}

/// Swap unswapped proofs at the mint for fresh signatures.
///
/// This prevents double-spend by exchanging harvested proofs for new ones
/// that only the mobile wallet knows the secrets to. Each tranche unit is
/// swapped separately, onto its own active keyset. Proofs off their unit's
/// active keyset (an older cohort, or the legacy `ehash` unit) cannot be
/// swapped and stay unswapped; they are reported in `skipped_*`.
#[uniffi::export]
pub fn swap_pending_proofs(mint_node_id: String, store_path: String) -> Result<SwapResult, Error> {
    crate::android_init::runtime().block_on(swap_pending_proofs_inner(mint_node_id, store_path))
}

async fn swap_pending_proofs_inner(
    mint_node_id: String,
    store_path: String,
) -> Result<SwapResult, Error> {
    let path = PathBuf::from(&store_path);
    let store = ProofStore::load(&path)?;

    if store.pending_swaps.is_empty() && store.proofs.iter().all(|p| p.swapped) {
        return Ok(SwapResult::empty());
    }

    // Connect to mint
    let mut conn = MintConnection::new(mint_node_id);
    conn.connect().await?;

    // Finish swaps interrupted after the request was sent, before swapping
    // anything new.
    recover_pending_swaps(&conn, &path).await?;

    // Find unswapped proofs, skipping inputs of swaps still unresolved
    let store = ProofStore::load(&path)?;
    let in_flight: HashSet<&str> = store
        .pending_swaps
        .iter()
        .flat_map(|s| s.inputs.iter().map(String::as_str))
        .collect();
    let unswapped: Vec<&StoredProof> = store
        .proofs
        .iter()
        .filter(|p| !p.swapped && !in_flight.contains(p.secret.as_str()))
        .collect();

    if unswapped.is_empty() {
        return Ok(SwapResult::empty());
    }

    let directory = get_keyset_directory(&conn).await?;
    let (groups, skipped) = plan_swaps(&directory, &unswapped);

    let mut result = SwapResult::empty();
    result.skipped_count = skipped.len() as u32;
    result.skipped_amount = skipped.iter().map(|p| p.amount).sum();
    if !skipped.is_empty() {
        warn!(
            "Leaving {} proofs ({} ehash) unswapped: not on their unit's active keyset",
            result.skipped_count, result.skipped_amount
        );
    }

    for (keyset_id, proofs) in groups {
        let amount = swap_group(&conn, &path, keyset_id, &proofs).await?;
        result.swapped_count += proofs.len() as u32;
        result.total_amount += amount;
    }
    Ok(result)
}

/// Splits unswapped proofs into swappable groups, keyed by keyset (each is
/// the active keyset of its unit, so it is also the output keyset), and the
/// proofs that cannot be swapped.
fn plan_swaps<'a>(
    directory: &KeysetDirectory,
    unswapped: &[&'a StoredProof],
) -> (
    BTreeMap<KeysetId, Vec<&'a StoredProof>>,
    Vec<&'a StoredProof>,
) {
    let mut groups: BTreeMap<KeysetId, Vec<&StoredProof>> = BTreeMap::new();
    let mut skipped = Vec::new();
    for &p in unswapped {
        match KeysetId::from_str(&p.keyset_id) {
            Ok(id) if directory.is_swappable(&p.keyset_id) => groups.entry(id).or_default().push(p),
            _ => skipped.push(p),
        }
    }
    (groups, skipped)
}

/// Swaps one group of proofs on `keyset_id` for fresh outputs on the same
/// keyset. Returns the amount swapped.
async fn swap_group(
    conn: &MintConnection,
    path: &PathBuf,
    keyset_id: KeysetId,
    group: &[&StoredProof],
) -> Result<u64, Error> {
    let total_amount: u64 = group.iter().map(|p| p.amount).sum();
    info!(
        "Swapping {} unswapped proofs totaling {} ehash on keyset {}",
        group.len(),
        total_amount,
        keyset_id
    );

    // Get keys for this keyset
    let keys = get_keyset_keys(conn, &keyset_id).await?;

    // Convert stored proofs to cashu Proof objects
    let input_proofs: Vec<Proof> = group
        .iter()
        .map(|sp| stored_proof_to_cashu(sp))
        .collect::<Result<Vec<_>, _>>()?;

    // Generate fresh output blinded messages
    let amount = Amount::from(total_amount);
    let fee_and_amounts = (0u64, (0..32).map(|x| 2u64.pow(x)).collect::<Vec<_>>()).into();
    let pre_mint = PreMintSecrets::random(keyset_id, amount, &SplitTarget::None, &fee_and_amounts)
        .map_err(|e| Error::Wallet(format!("Failed to generate PreMintSecrets: {e}")))?;

    let outputs = pre_mint.blinded_messages();
    debug!(
        "Swap: {} input proofs, {} output blinded messages",
        input_proofs.len(),
        outputs.len()
    );

    // Determine mint_url from old proofs (they all came from same mint)
    let mint_url = group
        .first()
        .map(|p| p.mint_url.clone())
        .unwrap_or_default();
    let old_secrets: Vec<String> = group.iter().map(|p| p.secret.clone()).collect();

    // Journal the outputs before sending: once the mint signs, the inputs
    // are spent and the fresh proofs only exist in these secrets.
    let pending = PendingSwap::new(&mint_url, old_secrets.clone(), &pre_mint);
    let pending_id = pending.id.clone();
    ProofStore::with_locked(path, |store| {
        store.pending_swaps.push(pending);
        Ok(())
    })?;

    // Build and send swap request
    let request = SwapRequest::new(input_proofs, outputs);
    let request_json = serde_json::to_value(&request)
        .map_err(|e| Error::Serialization(format!("Failed to serialize swap request: {e}")))?;

    let response = match rpc_swap(conn, request_json).await {
        Ok(r) => r,
        Err(e) => {
            // A rejection means nothing was signed; anything else (lost
            // connection) may have been, so the entry is kept for recovery.
            if is_mint_rejection(&e) {
                drop_pending_swap(path, &pending_id)?;
            }
            return Err(e);
        }
    };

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
        fresh_proofs
            .iter()
            .map(|p| u64::from(p.amount))
            .sum::<u64>()
    );

    // Store the fresh proofs, drop the spent ones and clear the journal
    // entry in one locked write.
    commit_swap(path, &pending_id, &fresh_proofs, &mint_url, &old_secrets)?;

    Ok(total_amount)
}

/// Whether an error is a definite rejection from the mint (see `rpc_call`),
/// as opposed to a lost connection after which the request may have been
/// processed.
fn is_mint_rejection(err: &Error) -> bool {
    matches!(err, Error::Daemon(msg) if msg.starts_with("Mint error ("))
}

fn drop_pending_swap(path: &PathBuf, id: &str) -> Result<(), Error> {
    ProofStore::with_locked(path, |store| {
        store.pending_swaps.retain(|s| s.id != id);
        Ok(())
    })
}

/// Adds the fresh proofs of swap `id`, removes its inputs and clears the
/// journal entry, all in one locked write.
fn commit_swap(
    path: &PathBuf,
    id: &str,
    fresh: &[Proof],
    mint_url: &str,
    inputs: &[String],
) -> Result<(), Error> {
    let fresh_stored: Vec<StoredProof> = fresh
        .iter()
        .map(|p| StoredProof {
            amount: u64::from(p.amount),
            keyset_id: p.keyset_id.to_string(),
            secret: p.secret.to_string(),
            c: p.c.to_string(),
            mint_url: mint_url.to_string(),
            // Fresh from the mint; only this wallet knows the secrets.
            swapped: true,
        })
        .collect();
    ProofStore::with_locked(path, |store| {
        store.add_proofs(fresh_stored);
        store.proofs.retain(|p| !inputs.contains(&p.secret));
        store.pending_swaps.retain(|s| s.id != id);
        Ok(())
    })
}

/// Resolves journaled swaps via NUT-09 restore: stores the proofs for any
/// outputs the mint signed; drops entries the mint never saw once they are
/// older than [`PENDING_DROP_GRACE_SECS`]. Returns the amount recovered.
async fn recover_pending_swaps(conn: &MintConnection, path: &PathBuf) -> Result<u64, Error> {
    let pending = ProofStore::load(path)?.pending_swaps;
    let mut recovered = 0;
    for entry in pending {
        let request = entry.restore_request()?;
        let response = rpc_call(conn, "restore", request).await?;
        let response = response.get("result").cloned().unwrap_or(response);
        let response: RestoreResponse = serde_json::from_value(response)
            .map_err(|e| Error::Serialization(format!("Failed to parse restore response: {e}")))?;

        if response.signatures.is_empty() {
            if now_secs().saturating_sub(entry.created_at) >= PENDING_DROP_GRACE_SECS {
                info!("Dropping swap {} the mint never signed", entry.id);
                drop_pending_swap(path, &entry.id)?;
            }
            continue;
        }

        let mut keys = HashMap::new();
        for sig in &response.signatures {
            if let std::collections::hash_map::Entry::Vacant(v) = keys.entry(sig.keyset_id) {
                v.insert(get_keyset_keys(conn, &sig.keyset_id).await?);
            }
        }
        let proofs = entry.proofs_from_restore(&response, &keys)?;
        let amount: u64 = proofs.iter().map(|p| u64::from(p.amount)).sum();
        info!(
            "Recovered {} ehash from interrupted swap {}",
            amount, entry.id
        );
        commit_swap(path, &entry.id, &proofs, &entry.mint_url, &entry.inputs)?;
        recovered += amount;
    }
    Ok(recovered)
}

/// Journaled swaps with no signatures at the mint are only dropped after
/// this long, so a request still in flight is not mistaken for a lost one.
const PENDING_DROP_GRACE_SECS: u64 = 300;

impl PendingSwap {
    /// Journals the outputs of `pre_mint`.
    fn new(mint_url: &str, inputs: Vec<String>, pre_mint: &PreMintSecrets) -> Self {
        let outputs = pre_mint
            .secrets
            .iter()
            .map(|pm| PendingOutput {
                amount: pm.amount.into(),
                keyset_id: pm.blinded_message.keyset_id.to_string(),
                blinded: pm.blinded_message.blinded_secret.to_hex(),
                secret: pm.secret.to_string(),
                r: pm.r.to_secret_hex(),
            })
            .collect();
        Self {
            id: hex::encode(rand::random::<[u8; 16]>()),
            created_at: now_secs(),
            mint_url: mint_url.to_string(),
            inputs,
            outputs,
        }
    }

    /// NUT-09 request for the signatures on these outputs.
    fn restore_request(&self) -> Result<serde_json::Value, Error> {
        let outputs = self
            .outputs
            .iter()
            .map(|o| {
                let keyset_id = KeysetId::from_str(&o.keyset_id)
                    .map_err(|e| Error::Wallet(format!("Invalid keyset ID in journal: {e}")))?;
                let blinded = PublicKey::from_hex(&o.blinded)
                    .map_err(|e| Error::Wallet(format!("Invalid B_ in journal: {e}")))?;
                Ok(BlindedMessage::new(
                    Amount::from(o.amount),
                    keyset_id,
                    blinded,
                ))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        serde_json::to_value(RestoreRequest { outputs })
            .map_err(|e| Error::Serialization(format!("Failed to serialize restore request: {e}")))
    }

    /// Unblinds the restored signatures for our outputs.
    fn proofs_from_restore(
        &self,
        resp: &RestoreResponse,
        keys: &HashMap<KeysetId, Keys>,
    ) -> Result<Vec<Proof>, Error> {
        let by_blinded: HashMap<&str, &PendingOutput> = self
            .outputs
            .iter()
            .map(|o| (o.blinded.as_str(), o))
            .collect();
        let mut proofs = Vec::with_capacity(resp.signatures.len());
        for (output, sig) in resp.outputs.iter().zip(&resp.signatures) {
            let hex = output.blinded_secret.to_hex();
            let Some(ours) = by_blinded.get(hex.as_str()) else {
                continue;
            };
            let keyset_keys = keys
                .get(&sig.keyset_id)
                .ok_or_else(|| Error::Wallet(format!("No keys for keyset {}", sig.keyset_id)))?;
            let secret = Secret::from_str(&ours.secret)
                .map_err(|e| Error::Wallet(format!("Invalid secret in journal: {e}")))?;
            let r = SecretKey::from_hex(&ours.r)
                .map_err(|e| Error::Wallet(format!("Invalid r in journal: {e}")))?;
            proofs.extend(
                construct_proofs(vec![sig.clone()], vec![r], vec![secret], keyset_keys).map_err(
                    |e| Error::Wallet(format!("Failed to unblind restored signature: {e}")),
                )?,
            );
        }
        Ok(proofs)
    }
}

/// Fetch the keyset-to-unit map from the mint.
pub(crate) async fn get_keyset_directory(conn: &MintConnection) -> Result<KeysetDirectory, Error> {
    let response = rpc_call(conn, "get_keysets", serde_json::json!({})).await?;
    KeysetDirectory::from_json(response)
}

/// Local balance per unit (`ehash-t{i}`, legacy `ehash`, or `unknown` for
/// keysets the mint does not list), with how much sits on each unit's
/// active keyset and how much is still unswapped.
#[uniffi::export]
pub fn get_local_unit_balances(
    mint_node_id: String,
    store_path: String,
) -> Result<Vec<LocalUnitBalance>, Error> {
    crate::android_init::runtime().block_on(async {
        let store = ProofStore::load(&PathBuf::from(&store_path))?;
        let mut conn = MintConnection::new(mint_node_id);
        conn.connect().await?;
        let directory = get_keyset_directory(&conn).await?;
        Ok(directory.unit_balances(&store.proofs))
    })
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
    let mut bytes =
        serde_json::to_vec(&request).map_err(|e| Error::Serialization(e.to_string()))?;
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

    // The mint wraps successful replies as {"result": ...}.
    Ok(response.get("result").cloned().unwrap_or(response))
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

#[cfg(test)]
mod tests {
    use super::*;
    use cashu::dhke::sign_message;
    use cashu::nuts::nut00::BlindSignature;

    #[test]
    fn journaled_swap_is_rebuilt_from_restore() {
        let mut sks = BTreeMap::new();
        let mut pubs = BTreeMap::new();
        for i in 0..8 {
            let sk = SecretKey::generate();
            pubs.insert(Amount::from(1u64 << i), sk.public_key());
            sks.insert(Amount::from(1u64 << i), sk);
        }
        let keys = Keys::new(pubs);
        let id = KeysetId::v1_from_keys(&keys);
        let fee_and_amounts = (0u64, (0..8).map(|x| 1u64 << x).collect::<Vec<_>>()).into();
        let pre =
            PreMintSecrets::random(id, Amount::from(21), &SplitTarget::None, &fee_and_amounts)
                .unwrap();

        // Journal round-trips through the store file.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("proofs.json");
        ProofStore::with_locked(&path, |s| {
            s.pending_swaps
                .push(PendingSwap::new("m", vec!["old".into()], &pre));
            Ok(())
        })
        .unwrap();
        let entry = ProofStore::load(&path).unwrap().pending_swaps.remove(0);

        // The mint signed but the response was lost; restore returns the sigs.
        let req: RestoreRequest = serde_json::from_value(entry.restore_request().unwrap()).unwrap();
        assert_eq!(req.outputs, pre.blinded_messages());
        let signatures: Vec<BlindSignature> = req
            .outputs
            .iter()
            .map(|b| BlindSignature {
                amount: b.amount,
                keyset_id: id,
                c: sign_message(&sks[&b.amount], &b.blinded_secret).unwrap(),
                dleq: None,
            })
            .collect();
        let resp = RestoreResponse {
            outputs: req.outputs,
            signatures: signatures.clone(),
        };
        let proofs = entry
            .proofs_from_restore(&resp, &HashMap::from([(id, keys.clone())]))
            .unwrap();
        assert_eq!(
            proofs,
            construct_proofs(signatures, pre.rs(), pre.secrets(), &keys).unwrap()
        );

        commit_swap(&path, &entry.id, &proofs, "m", &entry.inputs).unwrap();
        let store = ProofStore::load(&path).unwrap();
        assert!(store.pending_swaps.is_empty());
        assert_eq!(store.balance(), 21);
        assert_eq!(store.unswapped_balance(), 0);
    }

    #[test]
    fn only_active_keyset_proofs_are_swapped() {
        let active = KeysetId::from_bytes(&[0, 1, 0, 0, 0, 0, 0, 1]).unwrap();
        let melting = KeysetId::from_bytes(&[0, 2, 0, 0, 0, 0, 0, 2]).unwrap();
        let other_unit = KeysetId::from_bytes(&[0, 3, 0, 0, 0, 0, 0, 3]).unwrap();
        let legacy = KeysetId::from_bytes(&[0, 4, 0, 0, 0, 0, 0, 4]).unwrap();
        let ks = |id: KeysetId, unit: &str, active: bool| serde_json::json!({"id": id.to_string(), "unit": unit, "active": active, "input_fee_ppk": 0});
        let directory = KeysetDirectory::from_json(serde_json::json!({
            "keysets": [
                ks(active, "ehash-t0", true),
                ks(melting, "ehash-t0", false),
                ks(other_unit, "ehash-t1", true),
                ks(legacy, "ehash", false),
            ]
        }))
        .unwrap();
        let proof = |id: &str, amount: u64| StoredProof {
            amount,
            keyset_id: id.to_string(),
            secret: format!("{id}-{amount}"),
            c: "c".into(),
            mint_url: "m".into(),
            swapped: false,
        };
        let proofs = [
            proof(&active.to_string(), 1),
            proof(&active.to_string(), 2),
            proof(&melting.to_string(), 4),
            proof(&other_unit.to_string(), 8),
            proof(&legacy.to_string(), 16),
            proof("not-a-keyset", 32),
        ];
        let refs: Vec<&StoredProof> = proofs.iter().collect();
        let (groups, skipped) = plan_swaps(&directory, &refs);

        // One group per unit, each on that unit's active keyset.
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[&active].iter().map(|p| p.amount).sum::<u64>(), 3);
        assert_eq!(groups[&other_unit].iter().map(|p| p.amount).sum::<u64>(), 8);
        let mut skipped: Vec<u64> = skipped.iter().map(|p| p.amount).collect();
        skipped.sort();
        assert_eq!(skipped, vec![4, 16, 32]);
    }

    #[test]
    fn only_mint_errors_count_as_rejections() {
        assert!(is_mint_rejection(&Error::Daemon(
            "Mint error (11001): token already spent".into()
        )));
        assert!(!is_mint_rejection(&Error::Daemon(
            "Failed to read response from mint: reset".into()
        )));
    }
}
