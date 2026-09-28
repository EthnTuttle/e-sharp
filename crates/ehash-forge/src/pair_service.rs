//! Iroh endpoint for mobile pairing.
//!
//! Runs a persistent Iroh endpoint that accepts incoming connections from
//! the mobile companion app. Handles the `pair` RPC to validate tokens and
//! add mobile devices to the allowlist, and the `harvest` RPC to pull tokens.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Instant;

use serde_json::json;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Mutex;

use cashu::mint_url::MintUrl;
use cashu::nuts::nut00::{Proof, Token};
use cashu::nuts::CurrencyUnit;
use cashu::Amount;

use ehash_cli::journal::OutgoingToken;
use ehash_cli::mint::StoredProof;
use ehash_cli::TokenStore;

use ehash_iroh::admission::AdmissionPolicy;
use ehash_iroh::alpn::ALPN_EHASH_RPC_V1;
use ehash_iroh::config::IrohConfig;
use ehash_iroh::conn::{Connection, Endpoint};
use ehash_iroh::endpoint::IrohEndpoint;
use ehash_iroh::types::{PairAck, PairRequest, ServiceHealth};

use crate::translator::TranslatorStatus;
use crate::wallet_task::KeysetUnits;

/// Shared state for the pair service, accessible from the UI thread.
pub struct PairServiceState {
    pub admission: Mutex<AdmissionPolicy>,
    pub node_id: String,
    pub mint_node_id: String,
    pub token_store_path: PathBuf,
    pub harvest_reserve: u64,
    /// Keyset -> unit, published by the wallet task. A harvest token
    /// carries one unit.
    pub keyset_units: KeysetUnits,
    /// Translator status, updated by the translator monitor task.
    pub translator_status: Mutex<TranslatorStatus>,
    /// When the pair service was started (for uptime calculation).
    pub started_at: Instant,
}

impl PairServiceState {
    /// Generate a new pair token registered with the admission policy.
    pub async fn generate_pair_token(&self) -> String {
        self.admission.lock().await.generate_pair_token()
    }
}

/// Start the pair service. Returns the shared state handle.
pub async fn start_pair_service(
    mint_node_id: &str,
    token_store_path: &PathBuf,
    harvest_reserve: u64,
    keyset_units: KeysetUnits,
) -> anyhow::Result<Arc<PairServiceState>> {
    let config_dir = forge_config_dir();
    let iroh_config = IrohConfig::default();

    let iroh_endpoint = IrohEndpoint::bind(&config_dir, &iroh_config).await?;
    let node_id = iroh_endpoint.node_id().to_string();

    let (endpoint, admission) = iroh_endpoint.into_parts();
    let state = Arc::new(PairServiceState {
        admission: Mutex::new(admission),
        node_id,
        mint_node_id: mint_node_id.to_string(),
        token_store_path: token_store_path.clone(),
        harvest_reserve,
        keyset_units,
        translator_status: Mutex::new(TranslatorStatus::default()),
        started_at: Instant::now(),
    });

    let state_clone = Arc::clone(&state);
    tokio::spawn(accept_loop(endpoint, state_clone));

    Ok(state)
}

/// Accept loop: handle incoming connections from mobile devices.
async fn accept_loop(endpoint: Endpoint, state: Arc<PairServiceState>) {
    loop {
        let incoming = match endpoint.accept().await {
            Some(incoming) => incoming,
            None => break,
        };

        let state = Arc::clone(&state);
        tokio::spawn(async move {
            let mut accepting = match incoming.accept() {
                Ok(accepting) => accepting,
                Err(e) => {
                    tracing::debug!("Failed to accept connection: {e}");
                    return;
                }
            };

            let alpn = match accepting.alpn().await {
                Ok(alpn) => alpn,
                Err(e) => {
                    tracing::debug!("Failed to read ALPN: {e}");
                    return;
                }
            };

            if &alpn[..] != ALPN_EHASH_RPC_V1 {
                tracing::debug!(
                    "Rejecting connection with unknown ALPN: {:?}",
                    String::from_utf8_lossy(&alpn)
                );
                return;
            }

            let conn: Connection = match accepting.await {
                Ok(c) => c,
                Err(e) => {
                    tracing::debug!("Connection handshake failed: {e}");
                    return;
                }
            };

            let peer_id = conn.remote_id().to_string();
            tracing::info!(peer = %peer_id, "Incoming pairing connection");

            if let Err(e) = handle_connection(conn, &peer_id, &state).await {
                tracing::debug!(peer = %peer_id, "Connection handler error: {e}");
            }
        });
    }
}

/// Handle a single connection: read JSON-newline RPC requests.
async fn handle_connection(
    conn: Connection,
    peer_id: &str,
    state: &PairServiceState,
) -> anyhow::Result<()> {
    let (send, recv) = conn.accept_bi().await?;
    let mut reader = BufReader::new(recv);
    let mut send = send;

    let mut line = String::new();
    reader.read_line(&mut line).await?;

    let response = match serde_json::from_str::<serde_json::Value>(line.trim()) {
        Ok(request) => {
            let method = request["method"].as_str().unwrap_or("");
            match method {
                "pair" => match serde_json::from_value::<PairRequest>(request["params"].clone()) {
                    Ok(params) => handle_pair(params, peer_id, state).await,
                    Err(e) => {
                        tracing::warn!(peer = %peer_id, "Invalid pair request params: {e}");
                        json!({ "error": format!("invalid params: {}", e) })
                    }
                },
                "harvest" => handle_harvest(state, peer_id).await,
                "get_mining_status" => handle_get_mining_status(state, peer_id).await,
                _ => {
                    json!({ "error": format!("unknown method: {}", method) })
                }
            }
        }
        Err(e) => {
            tracing::warn!(peer = %peer_id, "Invalid JSON request: {e}");
            json!({ "error": format!("invalid JSON: {}", e) })
        }
    };

    let mut response_bytes = serde_json::to_vec(&response)?;
    response_bytes.push(b'\n');
    send.write_all(&response_bytes).await?;
    send.finish()?;

    // Wait for the client to receive the response before dropping the connection
    let _ = send.stopped().await;

    Ok(())
}

/// Handle a pair request: validate token, add peer to allowlist.
async fn handle_pair(
    req: PairRequest,
    peer_id: &str,
    state: &PairServiceState,
) -> serde_json::Value {
    let mut admission = state.admission.lock().await;

    if admission.validate_pair_token(&req.pair_token, peer_id) {
        tracing::info!(peer = %peer_id, hpub = ?req.hpub, "Mobile device paired successfully");
        let mint_node_id = if state.mint_node_id.is_empty() {
            None
        } else {
            Some(state.mint_node_id.clone())
        };
        let ack = PairAck {
            daemon_name: "ehash-forge".to_string(),
            node_id: state.node_id.clone(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            status: ServiceHealth {
                service: "ehash-forge".to_string(),
                healthy: true,
                uptime_secs: 0,
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
            mint_node_id,
        };
        serde_json::to_value(ack).unwrap_or_default()
    } else {
        tracing::warn!(peer = %peer_id, "Pair token validation failed");
        json!({ "error": "invalid or expired pair token" })
    }
}

/// Handle a harvest request: return available tokens to paired mobile device.
async fn handle_harvest(state: &PairServiceState, peer_id: &str) -> serde_json::Value {
    // Check allowlist — only paired devices may harvest
    {
        let admission = state.admission.lock().await;
        if !admission.allows(peer_id) {
            return json!({"error": "not paired"});
        }
    }

    // Select, remove and record the harvested proofs in one locked
    // read-modify-write, so a concurrent mint/send cannot lose the update
    // and the token stays in the store's outgoing log if the reply is lost.
    let path = state.token_store_path.clone();
    let reserve = state.harvest_reserve;
    let mint_node_id = state.mint_node_id.clone();
    let keyset_units = match state.keyset_units.read() {
        Ok(map) => map.clone(),
        Err(_) => return json!({"error": "keyset units unavailable"}),
    };
    let harvested = tokio::task::spawn_blocking(move || {
        TokenStore::with_locked(&path, |store| {
            harvest_from_store(store, reserve, &mint_node_id, &keyset_units)
        })
    })
    .await;
    let (token_str, selected_total) = match harvested {
        Ok(Ok(Some(h))) => h,
        Ok(Ok(None)) => return json!({"result": {"token": null, "amount": 0}}),
        Ok(Err(e)) => return json!({"error": format!("Harvest failed: {:#}", e)}),
        Err(e) => return json!({"error": format!("Harvest task failed: {}", e)}),
    };

    tracing::info!(peer = %peer_id, amount = selected_total, "Harvest: tokens sent to mobile");
    json!({"result": {"token": token_str, "amount": selected_total}})
}

/// Takes what is above `reserve` out of `store` as a token (recorded in
/// the outgoing log), in the unit with the largest balance: a token carries
/// one unit. Proofs whose unit `keyset_units` does not know are left alone.
/// Returns the token and its amount, or `None` if nothing is available.
fn harvest_from_store(
    store: &mut TokenStore,
    reserve: u64,
    mint_node_id: &str,
    keyset_units: &HashMap<String, String>,
) -> anyhow::Result<Option<(String, u64)>> {
    // The unit with the largest balance
    let mut by_unit: BTreeMap<&str, u64> = BTreeMap::new();
    for p in &store.proofs {
        if let Some(unit) = keyset_units.get(&p.keyset_id) {
            *by_unit.entry(unit.as_str()).or_default() += p.amount;
        }
    }
    let Some((unit, unit_balance)) = by_unit
        .iter()
        .max_by_key(|(_, b)| **b)
        .map(|(u, b)| (u.to_string(), *b))
    else {
        return Ok(None);
    };

    // Calculate available (total - reserve), within that unit
    let available = store.balance().saturating_sub(reserve).min(unit_balance);
    if available == 0 {
        return Ok(None);
    }

    // Select proofs of the unit (greedy, largest first)
    let mut sorted: Vec<(usize, u64)> = store
        .proofs
        .iter()
        .enumerate()
        .filter(|(_, p)| keyset_units.get(&p.keyset_id) == Some(&unit))
        .map(|(i, p)| (i, p.amount))
        .collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1));

    let mut selected_indices = Vec::new();
    let mut selected_total = 0u64;
    for (idx, amount) in &sorted {
        if selected_total >= available {
            break;
        }
        selected_indices.push(*idx);
        selected_total += amount;
    }

    if selected_total == 0 {
        return Ok(None);
    }

    // Convert selected stored proofs to cashu Proofs
    let cashu_proofs = selected_indices
        .iter()
        .map(|&idx| stored_proof_to_cashu(&store.proofs[idx]))
        .collect::<Result<Vec<Proof>, String>>()
        .map_err(|e| anyhow::anyhow!("Invalid proof data: {}", e))?;

    // Build the iroh:// mint URL
    let mint_url_str = if mint_node_id.is_empty() {
        "iroh://mint".to_string()
    } else {
        format!("iroh://{}", mint_node_id)
    };
    let mint_url =
        MintUrl::from_str(&mint_url_str).map_err(|e| anyhow::anyhow!("Invalid mint URL: {}", e))?;

    // Build the cashu Token
    let token = Token::new(mint_url, cashu_proofs, None, CurrencyUnit::custom(unit));
    let token_str = token.to_string();

    // Remove harvested proofs from store
    let secrets_to_remove: Vec<String> = selected_indices
        .iter()
        .map(|&idx| store.proofs[idx].secret.clone())
        .collect();
    store.remove_proofs(&secrets_to_remove);
    store.push_outgoing(OutgoingToken::new(
        token_str.clone(),
        selected_total,
        "harvest",
    ));

    Ok(Some((token_str, selected_total)))
}

/// Handle a get_mining_status request/// Handle a get_mining_status request: return current translator/mining state.
async fn handle_get_mining_status(state: &PairServiceState, peer_id: &str) -> serde_json::Value {
    // Check allowlist — only paired devices may query status
    {
        let admission = state.admission.lock().await;
        if !admission.allows(peer_id) {
            return json!({"error": "not paired"});
        }
    }

    let translator = state.translator_status.lock().await;
    let uptime_secs = state.started_at.elapsed().as_secs();

    let is_mining = translator.active;
    let shares_submitted = translator.share_count.unwrap_or(0);
    // We report shares_accepted = shares_submitted since the translator
    // does not separately track rejections in logs.
    let shares_accepted = shares_submitted;
    let mode = if translator.state == "active" {
        "pool"
    } else {
        "solo"
    };

    json!({"result": {
        "is_mining": is_mining,
        "hashrate": 0.0,
        "shares_submitted": shares_submitted,
        "shares_accepted": shares_accepted,
        "uptime_secs": uptime_secs,
        "upstream": null,
        "mode": mode,
        "active_channels": 0u32,
    }})
}

/// Update the translator status held by the pair service.
///
/// Called from the app event loop when a new `TranslatorStatus` arrives.
impl PairServiceState {
    pub async fn update_translator_status(&self, status: TranslatorStatus) {
        *self.translator_status.lock().await = status;
    }
}

/// Convert a StoredProof to a cashu Proof.
fn stored_proof_to_cashu(stored: &StoredProof) -> Result<Proof, String> {
    Ok(Proof {
        amount: Amount::from(stored.amount),
        keyset_id: stored
            .keyset_id
            .parse()
            .map_err(|e| format!("Invalid keyset ID: {}", e))?,
        secret: stored
            .secret
            .parse()
            .map_err(|e| format!("Invalid secret: {}", e))?,
        c: stored
            .c
            .parse()
            .map_err(|e| format!("Invalid C value: {}", e))?,
        witness: None,
        dleq: None,
        p2pk_e: None,
    })
}

fn forge_config_dir() -> std::path::PathBuf {
    directories::BaseDirs::new()
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            std::path::PathBuf::from(home).join(".config")
        })
        .join("ehash-forge")
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: &str = "00a1b2c3d4e5f601";
    const T1: &str = "00a1b2c3d4e5f602";

    fn proof(keyset: &str, amount: u64) -> StoredProof {
        StoredProof {
            amount,
            keyset_id: keyset.into(),
            secret: cashu::secret::Secret::generate().to_string(),
            c: cashu::SecretKey::generate().public_key().to_hex(),
            mint_url: "iroh://mint".into(),
        }
    }

    #[test]
    fn harvest_takes_one_unit() {
        let units: HashMap<String, String> = [
            (T0.to_string(), "ehash-t0".to_string()),
            (T1.to_string(), "ehash-t1".to_string()),
        ]
        .into();
        let mut store = TokenStore::default();
        store.proofs = vec![
            proof(T0, 4),
            proof(T1, 8),
            proof(T1, 2),
            proof("00ffffffffffffff", 64),
        ];

        let (token, amount) = harvest_from_store(&mut store, 0, "", &units)
            .unwrap()
            .unwrap();
        assert_eq!(amount, 10);
        let token = Token::from_str(&token).unwrap();
        assert_eq!(token.unit(), Some(CurrencyUnit::custom("ehash-t1")));
        // The other unit and the unknown keyset stay.
        let left: Vec<u64> = store.proofs.iter().map(|p| p.amount).collect();
        assert_eq!(left, vec![4, 64]);

        // Nothing harvestable without known units.
        assert!(harvest_from_store(&mut store, 0, "", &HashMap::new())
            .unwrap()
            .is_none());
    }
}
