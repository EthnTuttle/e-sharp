//! Wallet background task — periodically queries the mint for state and handles melt commands.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{debug, error, info, warn};

use ehash_cli::{
    MintClient, TokenStore, select_proofs_for_amount, stored_proof_to_melt,
};
use ehash_cli::melt::{calculate_meltable_balance, KeysetLifecycleInfo, TrancheConfigResponse};
use ehash_cli::mint::token_store_path;
use ehash_cli::wallet::wallet_path;

use crate::channels::{ChannelInfo, KeysetBalance, KeysetLifecycle, NodeInfo, PendingMelt, SlotEvent, TrancheConfig, TrancheDisplay, WalletState};

/// Commands sent from the UI to the wallet background task.
#[derive(Debug, Clone)]
pub enum WalletCommand {
    /// Request an immediate balance refresh.
    RefreshBalance,
    /// Execute a melt operation.
    ExecuteMelt {
        keyset_id: String,
        amount: u64,
        invoice: String,
    },
    /// Connect to a Lightning peer.
    ConnectPeer {
        node_id: String,
        address: String,
    },
    /// Open a Lightning channel with a peer.
    OpenChannel {
        node_id: String,
        address: String,
        amount_sats: u64,
    },
    /// Close a Lightning channel.
    CloseChannel {
        channel_id: String,
        counterparty_node_id: String,
        force: bool,
    },
    /// Request an on-chain funding address from the LDK node.
    GetFundingAddress,
}

/// Runs the wallet background task.
///
/// Periodically polls the mint for keyset lifecycle info and reads the local
/// token store to build a `WalletState`. Also handles melt commands.
pub async fn wallet_task(
    mint_url: String,
    event_tx: Sender<SlotEvent>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<WalletCommand>,
    ctx: egui::Context,
) {
    let client = MintClient::new(&mint_url);

    // Determine the token store path from the wallet path
    let token_path = match wallet_path() {
        Ok(wp) => token_store_path(&wp),
        Err(e) => {
            warn!("Could not determine wallet path, using fallback: {}", e);
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            PathBuf::from(home).join(".ehash").join("tokens.json")
        }
    };

    let mut poll_interval = tokio::time::interval(Duration::from_secs(5));
    poll_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            _ = poll_interval.tick() => {
                let state = refresh_wallet_state(&client, &token_path).await;
                let _ = event_tx.send(SlotEvent::WalletUpdate(state));
                ctx.request_repaint();
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(WalletCommand::RefreshBalance) => {
                        debug!("Manual wallet refresh requested");
                        let state = refresh_wallet_state(&client, &token_path).await;
                        let _ = event_tx.send(SlotEvent::WalletUpdate(state));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::ExecuteMelt { keyset_id, amount, invoice }) => {
                        info!(keyset_id = %keyset_id, amount, "Executing melt");
                        handle_melt(&client, &token_path, &event_tx, &ctx, keyset_id, amount, invoice).await;
                    }
                    Some(WalletCommand::ConnectPeer { node_id, address }) => {
                        info!(node_id = %node_id, address = %address, "Connecting to peer");
                        handle_connect_peer(&client, &event_tx, &ctx, node_id, address).await;
                    }
                    Some(WalletCommand::OpenChannel { node_id, address, amount_sats }) => {
                        info!(node_id = %node_id, amount_sats, "Opening channel");
                        handle_open_channel(&client, &event_tx, &ctx, node_id, address, amount_sats).await;
                    }
                    Some(WalletCommand::CloseChannel { channel_id, counterparty_node_id, force }) => {
                        info!(channel_id = %channel_id, force, "Closing channel");
                        handle_close_channel(&client, &event_tx, &ctx, channel_id, counterparty_node_id, force).await;
                    }
                    Some(WalletCommand::GetFundingAddress) => {
                        debug!("Requesting funding address");
                        handle_get_funding_address(&client, &event_tx, &ctx).await;
                    }
                    None => {
                        // Channel closed, exit the task
                        info!("Wallet command channel closed, exiting wallet task");
                        return;
                    }
                }
            }
        }
    }
}

/// Fetch current wallet state from the mint and local token store.
async fn refresh_wallet_state(client: &MintClient, token_path: &PathBuf) -> WalletState {
    // Load local token store
    let token_store = match TokenStore::load(token_path) {
        Ok(ts) => ts,
        Err(e) => {
            debug!("Could not load token store: {}", e);
            TokenStore::default()
        }
    };

    let total_balance = token_store.balance();

    // Try to get keyset lifecycle info from the mint
    let keysets = match client.get_keysets_lifecycle().await {
        Ok(lifecycle_infos) => {
            build_keyset_balances(&token_store, &lifecycle_infos)
        }
        Err(e) => {
            debug!("Could not reach mint for keyset lifecycle: {}", e);
            build_keyset_balances_local(&token_store)
        }
    };

    // Fetch tranche config (lightweight, rarely changes)
    let tranche_config = match client.get_tranches().await {
        Ok(resp) => Some(convert_tranche_config(&resp)),
        Err(e) => {
            debug!("Could not fetch tranche config: {}", e);
            None
        }
    };

    // Fetch node info (mint info + BOLT12 offer + LDK status)
    let node_info = fetch_node_info(client).await;

    WalletState {
        total_balance,
        keysets,
        pending_melt: None,
        tranche_config,
        node_info,
    }
}

/// Convert the CLI tranche response into the GUI's internal representation.
fn convert_tranche_config(resp: &TrancheConfigResponse) -> TrancheConfig {
    let tranches = resp
        .tranches
        .iter()
        .map(|t| TrancheDisplay {
            index: t.index,
            tier_label: t.display.tier_label.clone(),
            difficulty_min: t.display.difficulty_min,
            difficulty_max: t.display.difficulty_max,
            payout_multiplier: t.display.payout_multiplier,
        })
        .collect();

    TrancheConfig {
        tranches,
        melting_expiry_blocks: resp.global.melting_expiry_blocks,
    }
}

/// Fetch node info from the mint's HTTP API.
async fn fetch_node_info(client: &MintClient) -> Option<NodeInfo> {
    let base_url = client.base_url();

    // Fetch /v1/info for basic mint info
    let info: serde_json::Value = match reqwest::Client::new()
        .get(format!("{}/v1/info", base_url))
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) => resp.json().await.unwrap_or_default(),
        Err(_) => return None,
    };

    let mint_name = info["name"].as_str().unwrap_or("Unknown").to_string();
    let mint_version = info["version"].as_str().unwrap_or("").to_string();

    // Fetch BOLT12 offer
    let bolt12_offer = match reqwest::Client::new()
        .get(format!("{}/v1/info/bolt12-offer", base_url))
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        Ok(resp) => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            body["offer"].as_str().map(|s| s.to_string())
        }
        Err(_) => None,
    };

    // Extract ports from the base URL
    let http_port = base_url
        .rsplit(':')
        .next()
        .and_then(|p| p.trim_end_matches('/').parse::<u16>().ok())
        .unwrap_or(8092);
    let sv2_port = http_port.wrapping_sub(1);

    // Try to get LDK info from the web port (http_port + 2 by convention)
    let ldk_web_port = http_port + 2;
    let (ldk_node_id, ldk_channels, ldk_onchain_balance, ldk_ln_balance) =
        fetch_ldk_info(ldk_web_port).await;

    Some(NodeInfo {
        mint_name,
        mint_version,
        sv2_port,
        http_port,
        authority_pubkey: info["pubkey"].as_str().unwrap_or("").to_string(),
        bolt12_offer,
        ldk_node_id,
        ldk_listen_port: Some(http_port + 1),
        ldk_channels,
        ldk_onchain_balance_sats: ldk_onchain_balance,
        ldk_ln_balance_sats: ldk_ln_balance,
    })
}

/// Attempt to fetch LDK node info from the web management port.
async fn fetch_ldk_info(web_port: u16) -> (Option<String>, Vec<ChannelInfo>, u64, u64) {
    let base = format!("http://127.0.0.1:{}", web_port);

    // Try /v1/ldk/info for node identity and on-chain balance
    let (node_id, onchain_balance) = match reqwest::Client::new()
        .get(format!("{}/v1/ldk/info", base))
        .timeout(Duration::from_secs(2))
        .send()
        .await
    {
        Ok(resp) => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            let nid = body["node_id"].as_str().map(|s| s.to_string());
            let balance = body["onchain_balance_sats"].as_u64().unwrap_or(0);
            (nid, balance)
        }
        Err(_) => (None, 0),
    };

    // Try /v1/ldk/channels for channel list
    let (channels, ln_balance) = match reqwest::Client::new()
        .get(format!("{}/v1/ldk/channels", base))
        .timeout(Duration::from_secs(2))
        .send()
        .await
    {
        Ok(resp) => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            let chans: Vec<ChannelInfo> = body
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(|ch| ChannelInfo {
                    channel_id: ch["channel_id"].as_str().unwrap_or("").to_string(),
                    peer_node_id: ch["peer_node_id"].as_str().unwrap_or("").to_string(),
                    capacity_sats: ch["capacity_sats"].as_u64().unwrap_or(0),
                    local_balance_sats: ch["local_balance_sats"].as_u64().unwrap_or(0),
                    remote_balance_sats: ch["remote_balance_sats"].as_u64().unwrap_or(0),
                    is_usable: ch["is_usable"].as_bool().unwrap_or(false),
                })
                .collect();
            let total_local: u64 = chans.iter().map(|c| c.local_balance_sats).sum();
            (chans, total_local)
        }
        Err(_) => (vec![], 0),
    };

    (node_id, channels, onchain_balance, ln_balance)
}

/// Build keyset balances by combining local token store with mint lifecycle data.
fn build_keyset_balances(
    token_store: &TokenStore,
    lifecycle_infos: &[KeysetLifecycleInfo],
) -> Vec<KeysetBalance> {
    let mut balances = Vec::new();

    for info in lifecycle_infos {
        let balance = calculate_meltable_balance(token_store, &info.keyset_id);
        let state = match info.state.to_lowercase().as_str() {
            "active" => KeysetLifecycle::Active,
            "calculating" => KeysetLifecycle::Calculating,
            "melting" => KeysetLifecycle::Melting,
            "expired" => KeysetLifecycle::Expired,
            _ => KeysetLifecycle::Active,
        };

        if balance > 0 || state == KeysetLifecycle::Melting {
            balances.push(KeysetBalance {
                keyset_id: info.keyset_id.clone(),
                balance,
                state,
                tranche_index: info.tranche_index,
            });
        }
    }

    // Also include any tokens from keysets not in the lifecycle list
    let known_ids: Vec<&str> = lifecycle_infos.iter().map(|i| i.keyset_id.as_str()).collect();
    let mut extra_keysets = std::collections::HashMap::<String, u64>::new();
    for proof in &token_store.proofs {
        if !known_ids.contains(&proof.keyset_id.as_str()) {
            *extra_keysets.entry(proof.keyset_id.clone()).or_insert(0) += proof.amount;
        }
    }
    for (keyset_id, balance) in extra_keysets {
        balances.push(KeysetBalance {
            keyset_id,
            balance,
            state: KeysetLifecycle::Active,
            tranche_index: 0,
        });
    }

    balances
}

/// Build keyset balances from local token store only (when mint is unreachable).
fn build_keyset_balances_local(token_store: &TokenStore) -> Vec<KeysetBalance> {
    let mut map = std::collections::HashMap::<String, u64>::new();
    for proof in &token_store.proofs {
        *map.entry(proof.keyset_id.clone()).or_insert(0) += proof.amount;
    }

    map.into_iter()
        .map(|(keyset_id, balance)| KeysetBalance {
            keyset_id,
            balance,
            state: KeysetLifecycle::Active,
            tranche_index: 0,
        })
        .collect()
}

/// Handle a melt command: create quote, select proofs, execute melt.
async fn handle_melt(
    client: &MintClient,
    token_path: &PathBuf,
    event_tx: &Sender<SlotEvent>,
    ctx: &egui::Context,
    keyset_id: String,
    amount: u64,
    invoice: String,
) {
    // Send a pending melt state to the UI immediately
    let pending = PendingMelt {
        keyset_id: keyset_id.clone(),
        amount,
        invoice: invoice.clone(),
        estimated_sats: 0,
    };
    let _ = event_tx.send(SlotEvent::WalletUpdate(WalletState {
        total_balance: 0, // will be corrected on next refresh
        keysets: Vec::new(),
        pending_melt: Some(pending),
        tranche_config: None,
        node_info: None,
    }));
    ctx.request_repaint();

    // Step 1: Create a melt quote
    let quote = match client.create_melt_quote(&keyset_id, amount, &invoice).await {
        Ok(q) => q,
        Err(e) => {
            error!("Failed to create melt quote: {}", e);
            send_melt_error(event_tx, ctx, &format!("Melt quote failed: {}", e));
            return;
        }
    };

    info!(
        quote_id = %quote.quote,
        amount = quote.amount,
        fee_reserve = quote.fee_reserve,
        "Melt quote created"
    );

    // Step 2: Load token store and select proofs
    let mut token_store = match TokenStore::load(token_path) {
        Ok(ts) => ts,
        Err(e) => {
            error!("Failed to load token store for melt: {}", e);
            send_melt_error(event_tx, ctx, &format!("Token store error: {}", e));
            return;
        }
    };

    let total_needed = quote.amount + quote.fee_reserve;
    let (proof_indices, _overage) = match select_proofs_for_amount(&token_store, &keyset_id, total_needed) {
        Ok(result) => result,
        Err(e) => {
            error!("Insufficient proofs for melt: {}", e);
            send_melt_error(event_tx, ctx, &format!("Insufficient balance: {}", e));
            return;
        }
    };

    // Convert selected proofs to melt format
    let proofs_for_melt: Vec<_> = proof_indices
        .iter()
        .map(|&idx| stored_proof_to_melt(&token_store.proofs[idx]))
        .collect();

    // Step 3: Execute the melt
    match client.execute_melt(&quote.quote, proofs_for_melt).await {
        Ok(result) => {
            info!(
                quote_id = %result.quote,
                amount = result.amount,
                state = %result.state,
                "Melt executed successfully"
            );

            // Remove spent proofs from the token store
            let spent_secrets: Vec<String> = proof_indices
                .iter()
                .map(|&idx| token_store.proofs[idx].secret.clone())
                .collect();
            token_store.remove_proofs(&spent_secrets);

            if let Err(e) = token_store.save(token_path) {
                error!("Failed to save token store after melt: {}", e);
            }

            // Refresh and send updated state
            let state = refresh_wallet_state(
                client,
                token_path,
            ).await;
            let _ = event_tx.send(SlotEvent::WalletUpdate(state));
            ctx.request_repaint();
        }
        Err(e) => {
            error!("Melt execution failed: {}", e);
            send_melt_error(event_tx, ctx, &format!("Melt failed: {}", e));
        }
    }
}

/// Send an error state back to the UI via the wallet update channel.
fn send_melt_error(event_tx: &Sender<SlotEvent>, ctx: &egui::Context, msg: &str) {
    let _ = event_tx.send(SlotEvent::Error {
        slot: 0,
        msg: msg.to_string(),
    });
    ctx.request_repaint();
}

/// Derive the LDK management API base URL from the MintClient's base URL.
fn ldk_base_url(client: &MintClient) -> String {
    let base_url = client.base_url();
    let http_port = base_url
        .rsplit(':')
        .next()
        .and_then(|p| p.trim_end_matches('/').parse::<u16>().ok())
        .unwrap_or(8092);
    let ldk_web_port = http_port + 2;
    format!("http://127.0.0.1:{}", ldk_web_port)
}

/// Handle a connect-peer command via the LDK management API.
async fn handle_connect_peer(
    client: &MintClient,
    event_tx: &Sender<SlotEvent>,
    ctx: &egui::Context,
    node_id: String,
    address: String,
) {
    let base = ldk_base_url(client);
    let body = serde_json::json!({
        "node_id": node_id,
        "address": address,
    });

    let result = reqwest::Client::new()
        .post(format!("{}/v1/ldk/peer/connect", base))
        .json(&body)
        .timeout(Duration::from_secs(10))
        .send()
        .await;

    let (success, message) = match result {
        Ok(resp) => {
            let status = resp.status();
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            if status.is_success() {
                (true, format!("Connected to peer {}", &node_id[..8.min(node_id.len())]))
            } else {
                let err = body["error"].as_str().unwrap_or("Unknown error");
                (false, format!("Peer connect failed: {}", err))
            }
        }
        Err(e) => (false, format!("Request failed: {}", e)),
    };

    let _ = event_tx.send(SlotEvent::LnOperationResult { success, message });
    ctx.request_repaint();
}

/// Handle an open-channel command via the LDK management API.
async fn handle_open_channel(
    client: &MintClient,
    event_tx: &Sender<SlotEvent>,
    ctx: &egui::Context,
    node_id: String,
    address: String,
    amount_sats: u64,
) {
    let base = ldk_base_url(client);
    let body = serde_json::json!({
        "node_id": node_id,
        "address": address,
        "amount_sats": amount_sats,
    });

    let result = reqwest::Client::new()
        .post(format!("{}/v1/ldk/channel/open", base))
        .json(&body)
        .timeout(Duration::from_secs(30))
        .send()
        .await;

    let (success, message) = match result {
        Ok(resp) => {
            let status = resp.status();
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            if status.is_success() {
                let chan_id = body["channel_id"].as_str().unwrap_or("pending");
                (true, format!("Channel opened ({}), funding {} sats", chan_id, amount_sats))
            } else {
                let err = body["error"].as_str().unwrap_or("Unknown error");
                (false, format!("Open channel failed: {}", err))
            }
        }
        Err(e) => (false, format!("Request failed: {}", e)),
    };

    let _ = event_tx.send(SlotEvent::LnOperationResult { success, message });
    ctx.request_repaint();
}

/// Handle a close-channel command via the LDK management API.
async fn handle_close_channel(
    client: &MintClient,
    event_tx: &Sender<SlotEvent>,
    ctx: &egui::Context,
    channel_id: String,
    counterparty_node_id: String,
    force: bool,
) {
    let base = ldk_base_url(client);
    let body = serde_json::json!({
        "channel_id": channel_id,
        "counterparty_node_id": counterparty_node_id,
        "force": force,
    });

    let result = reqwest::Client::new()
        .post(format!("{}/v1/ldk/channel/close", base))
        .json(&body)
        .timeout(Duration::from_secs(15))
        .send()
        .await;

    let (success, message) = match result {
        Ok(resp) => {
            let status = resp.status();
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            if status.is_success() {
                let kind = if force { "Force-closed" } else { "Closed" };
                (true, format!("{} channel {}", kind, &channel_id[..8.min(channel_id.len())]))
            } else {
                let err = body["error"].as_str().unwrap_or("Unknown error");
                (false, format!("Close channel failed: {}", err))
            }
        }
        Err(e) => (false, format!("Request failed: {}", e)),
    };

    let _ = event_tx.send(SlotEvent::LnOperationResult { success, message });
    ctx.request_repaint();
}

/// Handle a get-funding-address command via the LDK management API.
async fn handle_get_funding_address(
    client: &MintClient,
    event_tx: &Sender<SlotEvent>,
    ctx: &egui::Context,
) {
    let base = ldk_base_url(client);

    let result = reqwest::Client::new()
        .get(format!("{}/v1/ldk/onchain/address", base))
        .timeout(Duration::from_secs(5))
        .send()
        .await;

    match result {
        Ok(resp) => {
            let status = resp.status();
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            if status.is_success() {
                if let Some(address) = body["address"].as_str() {
                    let _ = event_tx.send(SlotEvent::FundingAddress(address.to_string()));
                } else {
                    let _ = event_tx.send(SlotEvent::LnOperationResult {
                        success: false,
                        message: "No address in response".to_string(),
                    });
                }
            } else {
                let err = body["error"].as_str().unwrap_or("Unknown error");
                let _ = event_tx.send(SlotEvent::LnOperationResult {
                    success: false,
                    message: format!("Get funding address failed: {}", err),
                });
            }
        }
        Err(e) => {
            let _ = event_tx.send(SlotEvent::LnOperationResult {
                success: false,
                message: format!("Request failed: {}", e),
            });
        }
    }

    ctx.request_repaint();
}
