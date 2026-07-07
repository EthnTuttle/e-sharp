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

use crate::channels::{
    BoltzInfo, BoltzSwapEntry, ChannelInfo, Event, KeysetBalance, KeysetLifecycle,
    LdkActionResult, LiquiditySummary, LnurlInvoiceEntry, LnurlStatus, LnurlViewState,
    NodeInfo, PaymentEntry, PaymentFilter, PaymentsSummary, PaymentsState, PeerInfo,
    PendingMelt, TrancheConfig, TrancheDisplay, WalletState,
};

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
    ConnectPeer { node_id: String, address: String },
    /// Open a Lightning channel.
    OpenChannel {
        node_id: String,
        address: String,
        amount_sats: u64,
        push_msat: Option<u64>,
    },
    /// Close a Lightning channel.
    CloseChannel {
        user_channel_id: String,
        counterparty_node_id: String,
        force: bool,
    },
    /// Fetch the on-chain funding address.
    GetFundingAddress,
    /// Fetch paginated payment history.
    FetchPayments { filter: PaymentFilter, page: u32 },
    /// Fetch 24h + all-time payment summary.
    FetchPaymentsSummary,
    /// Fetch LNURL endpoint status.
    FetchLnurlStatus,
    /// Fetch recent LNURL invoices.
    FetchLnurlInvoices,
    /// Send on-chain funds.
    SendOnchain { address: String, amount_sats: u64 },
    /// Fetch connected peers list.
    FetchPeers,
    /// Fetch Boltz swap info (fees, limits).
    BoltzGetInfo,
    /// Fetch active and historical Boltz swaps.
    BoltzListSwaps,
    /// Create a reverse swap (drain outbound → on-chain).
    BoltzCreateReverse { amount_sats: u64 },
    /// Create a submarine swap (on-chain → LN via invoice).
    BoltzCreateSubmarine { invoice: String },
}

/// Runs the wallet background task.
///
/// Periodically polls the mint for keyset lifecycle info and reads the local
/// token store to build a `WalletState`. Also handles melt commands.
pub async fn wallet_task(
    mint_url: String,
    event_tx: Sender<Event>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<WalletCommand>,
    ctx: egui::Context,
) {
    let client = MintClient::new(&mint_url);

    // Derive LDK web port from mint URL (convention: mint_port + 2)
    let ldk_web_port: u16 = mint_url
        .rsplit(':')
        .next()
        .and_then(|p| p.trim_end_matches('/').parse::<u16>().ok())
        .map(|p| p + 2)
        .unwrap_or(8094);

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
                let _ = event_tx.send(Event::WalletUpdate(state));
                ctx.request_repaint();
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(WalletCommand::RefreshBalance) => {
                        debug!("Manual wallet refresh requested");
                        let state = refresh_wallet_state(&client, &token_path).await;
                        let _ = event_tx.send(Event::WalletUpdate(state));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::ExecuteMelt { keyset_id, amount, invoice }) => {
                        info!(keyset_id = %keyset_id, amount, "Executing melt");
                        handle_melt(&client, &token_path, &event_tx, &ctx, keyset_id, amount, invoice).await;
                    }
                    Some(WalletCommand::ConnectPeer { node_id, address }) => {
                        let result = handle_ldk_connect(ldk_web_port, &node_id, &address).await;
                        send_ldk_result(&client, &token_path, &event_tx, &ctx, result).await;
                    }
                    Some(WalletCommand::OpenChannel { node_id, address, amount_sats, push_msat }) => {
                        let result = handle_ldk_open(ldk_web_port, &node_id, &address, amount_sats, push_msat).await;
                        send_ldk_result(&client, &token_path, &event_tx, &ctx, result).await;
                    }
                    Some(WalletCommand::CloseChannel { user_channel_id, counterparty_node_id, force }) => {
                        let result = handle_ldk_close(ldk_web_port, &user_channel_id, &counterparty_node_id, force).await;
                        send_ldk_result(&client, &token_path, &event_tx, &ctx, result).await;
                    }
                    Some(WalletCommand::GetFundingAddress) => {
                        let result = handle_ldk_get_address(ldk_web_port).await;
                        send_ldk_result(&client, &token_path, &event_tx, &ctx, result).await;
                    }
                    Some(WalletCommand::FetchPayments { filter, page }) => {
                        let state = fetch_payments(ldk_web_port, filter, page).await;
                        let _ = event_tx.send(Event::PaymentsUpdate(state));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::FetchPaymentsSummary) => {
                        let summary = fetch_payments_summary(ldk_web_port).await;
                        let _ = event_tx.send(Event::PaymentsSummaryUpdate(summary));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::FetchLnurlStatus) => {
                        let state = fetch_lnurl_status(ldk_web_port).await;
                        let _ = event_tx.send(Event::LnurlUpdate(state));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::FetchLnurlInvoices) => {
                        let invoices = fetch_lnurl_invoices(ldk_web_port).await;
                        let _ = event_tx.send(Event::LnurlInvoicesUpdate(invoices));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::SendOnchain { address, amount_sats }) => {
                        let result = handle_send_onchain(ldk_web_port, &address, amount_sats).await;
                        send_ldk_result(&client, &token_path, &event_tx, &ctx, result).await;
                    }
                    Some(WalletCommand::FetchPeers) => {
                        let peers = fetch_peers(ldk_web_port).await;
                        let _ = event_tx.send(Event::PeersUpdate(peers));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::BoltzGetInfo) => {
                        handle_boltz_get_info(&client, &event_tx, &ctx).await;
                    }
                    Some(WalletCommand::BoltzListSwaps) => {
                        handle_boltz_list_swaps(&client, &event_tx, &ctx).await;
                    }
                    Some(WalletCommand::BoltzCreateReverse { amount_sats }) => {
                        handle_boltz_create_reverse(&client, &event_tx, &ctx, amount_sats).await;
                    }
                    Some(WalletCommand::BoltzCreateSubmarine { invoice }) => {
                        handle_boltz_create_submarine(&client, &event_tx, &ctx, &invoice).await;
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
        ldk_action_result: None,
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
            let arr = body["channels"].as_array().or_else(|| body.as_array());
            let chans: Vec<ChannelInfo> = arr
                .unwrap_or(&vec![])
                .iter()
                .map(|ch| ChannelInfo {
                    user_channel_id: ch["user_channel_id"]
                        .as_str()
                        .unwrap_or("")
                        .to_string(),
                    channel_id: ch["channel_id"]
                        .as_str()
                        .unwrap_or("")
                        .to_string(),
                    peer_node_id: ch["counterparty_node_id"]
                        .as_str()
                        .or_else(|| ch["peer_node_id"].as_str())
                        .unwrap_or("")
                        .to_string(),
                    capacity_sats: ch["capacity_sats"].as_u64().unwrap_or(0),
                    local_balance_sats: ch["local_balance_msat"]
                        .as_u64()
                        .map(|m| m / 1000)
                        .or_else(|| ch["local_balance_sats"].as_u64())
                        .unwrap_or(0),
                    remote_balance_sats: ch["inbound_capacity_msat"]
                        .as_u64()
                        .map(|m| m / 1000)
                        .or_else(|| ch["remote_balance_sats"].as_u64())
                        .unwrap_or(0),
                    inbound_capacity_msat: ch["inbound_capacity_msat"].as_u64().unwrap_or(0),
                    is_usable: ch["is_usable"].as_bool().unwrap_or(false),
                    is_ready: ch["is_ready"].as_bool().unwrap_or(false),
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
    event_tx: &Sender<Event>,
    ctx: &egui::Context,
    keyset_id: String,
    amount: u64,
    invoice: String,
) {
    // Send a pending melt state to the UI immediately
    let pending = PendingMelt {
        keyset_id: keyset_id.clone(),
        amount,
    };
    let _ = event_tx.send(Event::WalletUpdate(WalletState {
        total_balance: 0,
        keysets: Vec::new(),
        pending_melt: Some(pending),
        tranche_config: None,
        node_info: None,
        ldk_action_result: None,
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
            let _ = event_tx.send(Event::WalletUpdate(state));
            ctx.request_repaint();
        }
        Err(e) => {
            error!("Melt execution failed: {}", e);
            send_melt_error(event_tx, ctx, &format!("Melt failed: {}", e));
        }
    }
}

/// Send an error state back to the UI via the wallet update channel.
fn send_melt_error(event_tx: &Sender<Event>, ctx: &egui::Context, msg: &str) {
    let _ = event_tx.send(Event::Error {
        msg: msg.to_string(),
    });
    ctx.request_repaint();
}

/// Send an LDK action result + refreshed wallet state.
async fn send_ldk_result(
    client: &MintClient,
    token_path: &PathBuf,
    event_tx: &Sender<Event>,
    ctx: &egui::Context,
    result: LdkActionResult,
) {
    let mut state = refresh_wallet_state(client, token_path).await;
    state.ldk_action_result = Some(result);
    let _ = event_tx.send(Event::WalletUpdate(state));
    ctx.request_repaint();
}

async fn handle_ldk_connect(web_port: u16, node_id: &str, address: &str) -> LdkActionResult {
    let url = format!("http://127.0.0.1:{}/v1/ldk/peers/connect", web_port);
    let body = serde_json::json!({ "node_id": node_id, "address": address });

    match reqwest::Client::new()
        .post(&url)
        .json(&body)
        .timeout(Duration::from_secs(10))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            LdkActionResult::Success(format!("Connected to {}", &node_id[..12.min(node_id.len())]))
        }
        Ok(resp) => {
            let text = resp.text().await.unwrap_or_default();
            LdkActionResult::Error(format!("Connect failed: {}", text))
        }
        Err(e) => LdkActionResult::Error(format!("Connect failed: {}", e)),
    }
}

async fn handle_ldk_open(
    web_port: u16,
    node_id: &str,
    address: &str,
    amount_sats: u64,
    push_msat: Option<u64>,
) -> LdkActionResult {
    let url = format!("http://127.0.0.1:{}/v1/ldk/channels/open", web_port);
    let mut body = serde_json::json!({
        "node_id": node_id,
        "address": address,
        "amount_sats": amount_sats,
    });
    if let Some(push) = push_msat {
        body["push_msat"] = serde_json::json!(push);
    }

    match reqwest::Client::new()
        .post(&url)
        .json(&body)
        .timeout(Duration::from_secs(15))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            LdkActionResult::Success(format!("Channel opening ({} sats)", amount_sats))
        }
        Ok(resp) => {
            let text = resp.text().await.unwrap_or_default();
            LdkActionResult::Error(format!("Open channel failed: {}", text))
        }
        Err(e) => LdkActionResult::Error(format!("Open channel failed: {}", e)),
    }
}

async fn handle_ldk_close(
    web_port: u16,
    user_channel_id: &str,
    counterparty_node_id: &str,
    force: bool,
) -> LdkActionResult {
    let url = format!("http://127.0.0.1:{}/v1/ldk/channels/close", web_port);
    let body = serde_json::json!({
        "user_channel_id": user_channel_id,
        "counterparty_node_id": counterparty_node_id,
        "force": force,
    });

    match reqwest::Client::new()
        .post(&url)
        .json(&body)
        .timeout(Duration::from_secs(10))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let label = if force { "Force closing" } else { "Closing" };
            LdkActionResult::Success(format!("{} channel", label))
        }
        Ok(resp) => {
            let text = resp.text().await.unwrap_or_default();
            LdkActionResult::Error(format!("Close failed: {}", text))
        }
        Err(e) => LdkActionResult::Error(format!("Close failed: {}", e)),
    }
}

async fn handle_ldk_get_address(web_port: u16) -> LdkActionResult {
    let url = format!("http://127.0.0.1:{}/v1/ldk/wallet/address", web_port);

    match reqwest::Client::new()
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            let addr = body["address"].as_str().unwrap_or("unknown").to_string();
            LdkActionResult::Success(addr)
        }
        Ok(resp) => {
            let text = resp.text().await.unwrap_or_default();
            LdkActionResult::Error(format!("Get address failed: {}", text))
        }
        Err(e) => LdkActionResult::Error(format!("Get address failed: {}", e)),
    }
}

// ─── Lightning View Fetch Functions ─────────────────────────────────────────

async fn fetch_payments(web_port: u16, filter: PaymentFilter, page: u32) -> PaymentsState {
    let url = format!(
        "http://127.0.0.1:{}/v1/ldk/payments?filter={}&page={}&per_page=25",
        web_port,
        filter.as_query(),
        page
    );

    match reqwest::Client::new()
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            let entries = body["payments"]
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(|p| PaymentEntry {
                    payment_id: p["payment_id"].as_str().unwrap_or("").to_string(),
                    direction: p["direction"].as_str().unwrap_or("").to_string(),
                    amount_msat: p["amount_msat"].as_u64(),
                    status: p["status"].as_str().unwrap_or("").to_string(),
                    kind: p["kind"].as_str().unwrap_or("").to_string(),
                    timestamp: p["timestamp"].as_u64(),
                    payment_hash: p["payment_hash"].as_str().map(|s| s.to_string()),
                })
                .collect();
            let total_count = body["total_count"].as_u64().unwrap_or(0) as usize;

            PaymentsState {
                entries,
                summary: None,
                filter,
                page,
                total_count,
                loading: false,
            }
        }
        _ => PaymentsState {
            entries: vec![],
            summary: None,
            filter,
            page,
            total_count: 0,
            loading: false,
        },
    }
}

async fn fetch_payments_summary(web_port: u16) -> Option<PaymentsSummary> {
    let url = format!("http://127.0.0.1:{}/v1/ldk/payments/summary", web_port);

    match reqwest::Client::new()
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            Some(PaymentsSummary {
                inbound_24h_msat: body["inbound_24h_msat"].as_u64().unwrap_or(0),
                outbound_24h_msat: body["outbound_24h_msat"].as_u64().unwrap_or(0),
                total_inbound_msat: body["total_inbound_msat"].as_u64().unwrap_or(0),
                total_outbound_msat: body["total_outbound_msat"].as_u64().unwrap_or(0),
                total_count: body["total_count"].as_u64().unwrap_or(0) as usize,
            })
        }
        _ => None,
    }
}

async fn fetch_lnurl_status(web_port: u16) -> LnurlViewState {
    let url = format!("http://127.0.0.1:{}/v1/lnurl/status", web_port);

    match reqwest::Client::new()
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            LnurlViewState {
                status: Some(LnurlStatus {
                    enabled: body["enabled"].as_bool().unwrap_or(false),
                    lightning_address: body["lightning_address"].as_str().unwrap_or("").to_string(),
                    domain: body["domain"].as_str().unwrap_or("").to_string(),
                    min_sendable_msat: body["min_sendable_msat"].as_u64().unwrap_or(0),
                    max_sendable_msat: body["max_sendable_msat"].as_u64().unwrap_or(0),
                    invoices_issued: body["invoices_issued"].as_u64().unwrap_or(0) as u32,
                    invoices_paid: body["invoices_paid"].as_u64().unwrap_or(0) as u32,
                }),
                invoices: vec![],
                loading: false,
            }
        }
        _ => LnurlViewState::default(),
    }
}

async fn fetch_lnurl_invoices(web_port: u16) -> Vec<LnurlInvoiceEntry> {
    let url = format!("http://127.0.0.1:{}/v1/lnurl/invoices?limit=50", web_port);

    match reqwest::Client::new()
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            body["invoices"]
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(|inv| LnurlInvoiceEntry {
                    payment_hash: inv["payment_hash"].as_str().unwrap_or("").to_string(),
                    amount_msat: inv["amount_msat"].as_u64().unwrap_or(0),
                    created_at: inv["created_at"].as_u64().unwrap_or(0),
                    comment: inv["comment"].as_str().map(|s| s.to_string()),
                    settled: inv["settled"].as_bool().unwrap_or(false),
                })
                .collect()
        }
        _ => vec![],
    }
}

async fn handle_send_onchain(web_port: u16, address: &str, amount_sats: u64) -> LdkActionResult {
    let url = format!("http://127.0.0.1:{}/v1/ldk/wallet/send", web_port);
    let body = serde_json::json!({ "address": address, "amount_sats": amount_sats });

    match reqwest::Client::new()
        .post(&url)
        .json(&body)
        .timeout(Duration::from_secs(10))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            LdkActionResult::Success(format!("Sent {} sats on-chain", amount_sats))
        }
        Ok(resp) => {
            let text = resp.text().await.unwrap_or_default();
            LdkActionResult::Error(format!("Send failed: {}", text))
        }
        Err(e) => LdkActionResult::Error(format!("Send failed: {}", e)),
    }
}

async fn fetch_peers(web_port: u16) -> Vec<PeerInfo> {
    let url = format!("http://127.0.0.1:{}/v1/ldk/peers", web_port);

    match reqwest::Client::new()
        .get(&url)
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            body["peers"]
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(|p| PeerInfo {
                    node_id: p["node_id"].as_str().unwrap_or("").to_string(),
                    address: p["address"].as_str().unwrap_or("").to_string(),
                    is_connected: p["is_connected"].as_bool().unwrap_or(false),
                })
                .collect()
        }
        _ => vec![],
    }
}

// ─── Boltz swap handlers ───────────────────────────────────────────────────

async fn handle_boltz_get_info(
    client: &MintClient,
    event_tx: &Sender<Event>,
    ctx: &egui::Context,
) {
    let url = format!("{}/v1/boltz/info", client.base_url());
    match reqwest::Client::new()
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            let info = BoltzInfo {
                enabled: body["enabled"].as_bool().unwrap_or(false),
                network: body["network"].as_str().unwrap_or("").to_string(),
                claim_chain: body["claim_chain"].as_str().unwrap_or("").to_string(),
                min_sats: body["limits"]["minimal"].as_u64().unwrap_or(0),
                max_sats: body["limits"]["maximal"].as_u64().unwrap_or(0),
            };
            let _ = event_tx.send(Event::BoltzInfoUpdate(info));
            ctx.request_repaint();
        }
        Ok(resp) => {
            debug!("Boltz info request failed: {}", resp.status());
        }
        Err(e) => {
            debug!("Boltz info request error: {}", e);
        }
    }
}

async fn handle_boltz_list_swaps(
    client: &MintClient,
    event_tx: &Sender<Event>,
    ctx: &egui::Context,
) {
    let url = format!("{}/v1/boltz/swaps", client.base_url());
    match reqwest::Client::new()
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: Vec<serde_json::Value> = resp.json().await.unwrap_or_default();
            let mut active = Vec::new();
            let mut history = Vec::new();

            for swap in body {
                let entry = BoltzSwapEntry {
                    id: swap["id"].as_str().unwrap_or("").to_string(),
                    swap_type: swap["swap_type"].as_str().unwrap_or("").to_string(),
                    status: swap["status"].as_str().unwrap_or("").to_string(),
                    amount_sats: swap["amount_sats"].as_u64().unwrap_or(0),
                    created_at: swap["created_at"].as_str().unwrap_or("").to_string(),
                };
                let is_terminal = matches!(
                    entry.status.as_str(),
                    "claimed" | "refunded" | "expired" | "failed"
                );
                if is_terminal {
                    history.push(entry);
                } else {
                    active.push(entry);
                }
            }

            let _ = event_tx.send(Event::BoltzSwapsUpdate { active, history });
            ctx.request_repaint();
        }
        _ => {}
    }
}

async fn handle_boltz_create_reverse(
    client: &MintClient,
    event_tx: &Sender<Event>,
    ctx: &egui::Context,
    amount_sats: u64,
) {
    let url = format!("{}/v1/boltz/swap/reverse", client.base_url());
    let body = serde_json::json!({ "amount_sats": amount_sats });

    match reqwest::Client::new()
        .post(&url)
        .json(&body)
        .timeout(Duration::from_secs(15))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let data: serde_json::Value = resp.json().await.unwrap_or_default();
            let swap_id = data["swap_id"].as_str().unwrap_or("").to_string();
            let _ = event_tx.send(Event::BoltzSwapCreated(swap_id));
            ctx.request_repaint();
        }
        Ok(resp) => {
            let status = resp.status();
            let msg = resp.text().await.unwrap_or_default();
            let _ = event_tx.send(Event::BoltzError(format!("Reverse swap failed ({status}): {msg}")));
            ctx.request_repaint();
        }
        Err(e) => {
            let _ = event_tx.send(Event::BoltzError(format!("Network error: {e}")));
            ctx.request_repaint();
        }
    }
}

async fn handle_boltz_create_submarine(
    client: &MintClient,
    event_tx: &Sender<Event>,
    ctx: &egui::Context,
    invoice: &str,
) {
    let url = format!("{}/v1/boltz/swap/submarine", client.base_url());
    let body = serde_json::json!({ "invoice": invoice });

    match reqwest::Client::new()
        .post(&url)
        .json(&body)
        .timeout(Duration::from_secs(15))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let data: serde_json::Value = resp.json().await.unwrap_or_default();
            let swap_id = data["swap_id"].as_str().unwrap_or("").to_string();
            let _ = event_tx.send(Event::BoltzSwapCreated(swap_id));
            ctx.request_repaint();
        }
        Ok(resp) => {
            let status = resp.status();
            let msg = resp.text().await.unwrap_or_default();
            let _ = event_tx.send(Event::BoltzError(format!("Submarine swap failed ({status}): {msg}")));
            ctx.request_repaint();
        }
        Err(e) => {
            let _ = event_tx.send(Event::BoltzError(format!("Network error: {e}")));
            ctx.request_repaint();
        }
    }
}
