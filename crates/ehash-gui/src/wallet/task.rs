//! Wallet background task — periodically queries the mint for state and handles melt commands.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;
use tokio::sync::watch;
use tracing::{debug, error, info, warn};

use crate::supervisor::endpoints::Endpoints;

use ehash_cli::melt::{calculate_meltable_balance, KeysetLifecycleInfo, TrancheConfigResponse};
use ehash_cli::mint::token_store_path;
use ehash_cli::units::{ehash_unit_kind, KeysetDirectory, UNKNOWN_UNIT};
use ehash_cli::wallet::wallet_path;
use ehash_cli::{select_proofs_for_amount, stored_proof_to_melt, MintClient, TokenStore};

use crate::channels::{
    BoltzInfo, BoltzSwapEntry, ChannelInfo, Event, KeysetBalance, KeysetLifecycle, LdkActionResult,
    LnurlInvoiceEntry, LnurlStatus, LnurlViewState, NodeInfo, PaymentEntry, PaymentFilter,
    PaymentsState, PaymentsSummary, PeerInfo, PendingMelt, TrancheConfig, TrancheDisplay,
    WalletState,
};
use crate::wallet::tranche::tranche_balances;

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
    mut ep_rx: watch::Receiver<Endpoints>,
    event_tx: Sender<Event>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<WalletCommand>,
    ctx: egui::Context,
) {
    // Effective mint client + LDK port, updated whenever the supervisor
    // republishes endpoints. `None` means the mint is remote and its tunnel is
    // down (or no mint configured) — we then serve local-token-store data only
    // and refuse Lightning actions rather than hit a local daemon.
    let build = |ep: &Endpoints| -> (Option<MintClient>, Option<u16>, Option<u16>) {
        (
            ep.mint_url.as_deref().map(MintClient::new),
            ep.ldk_web_port,
            ep.mint_http_display_port,
        )
    };
    let (mut client, mut ldk_web_port, mut mint_http_display) = build(&ep_rx.borrow());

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
            res = ep_rx.changed() => {
                if res.is_err() {
                    // All senders dropped (supervisor gone) — exit instead of
                    // hot-spinning on an immediately-ready Err.
                    info!("Endpoints channel closed, exiting wallet task");
                    return;
                }
                let (c, l, d) = build(&ep_rx.borrow());
                client = c;
                ldk_web_port = l;
                mint_http_display = d;
            }
            _ = poll_interval.tick() => {
                let state = refresh_wallet_state(client.as_ref(), ldk_web_port, mint_http_display, &token_path).await;
                let _ = event_tx.send(Event::WalletUpdate(state));
                ctx.request_repaint();
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(WalletCommand::RefreshBalance) => {
                        debug!("Manual wallet refresh requested");
                        let state = refresh_wallet_state(client.as_ref(), ldk_web_port, mint_http_display, &token_path).await;
                        let _ = event_tx.send(Event::WalletUpdate(state));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::ExecuteMelt { keyset_id, amount, invoice }) => {
                        match client.as_ref() {
                            Some(c) => {
                                info!(keyset_id = %keyset_id, amount, "Executing melt");
                                handle_melt(c, ldk_web_port, mint_http_display, &token_path, &event_tx, &ctx, keyset_id, amount, invoice).await;
                            }
                            None => send_mint_unavailable(&event_tx, &ctx),
                        }
                    }
                    Some(WalletCommand::ConnectPeer { node_id, address }) => {
                        let result = match ldk_web_port {
                            Some(p) => handle_ldk_connect(p, &node_id, &address).await,
                            None => ldk_unavailable(),
                        };
                        send_ldk_result(client.as_ref(), ldk_web_port, mint_http_display, &token_path, &event_tx, &ctx, result).await;
                    }
                    Some(WalletCommand::OpenChannel { node_id, address, amount_sats, push_msat }) => {
                        let result = match ldk_web_port {
                            Some(p) => handle_ldk_open(p, &node_id, &address, amount_sats, push_msat).await,
                            None => ldk_unavailable(),
                        };
                        send_ldk_result(client.as_ref(), ldk_web_port, mint_http_display, &token_path, &event_tx, &ctx, result).await;
                    }
                    Some(WalletCommand::CloseChannel { user_channel_id, counterparty_node_id, force }) => {
                        let result = match ldk_web_port {
                            Some(p) => handle_ldk_close(p, &user_channel_id, &counterparty_node_id, force).await,
                            None => ldk_unavailable(),
                        };
                        send_ldk_result(client.as_ref(), ldk_web_port, mint_http_display, &token_path, &event_tx, &ctx, result).await;
                    }
                    Some(WalletCommand::GetFundingAddress) => {
                        let result = match ldk_web_port {
                            Some(p) => handle_ldk_get_address(p).await,
                            None => ldk_unavailable(),
                        };
                        send_ldk_result(client.as_ref(), ldk_web_port, mint_http_display, &token_path, &event_tx, &ctx, result).await;
                    }
                    Some(WalletCommand::FetchPayments { filter, page }) => {
                        // Emit cleared state when the LDK endpoint is unavailable
                        // so the panel blanks instead of showing stale data. Mark
                        // it `loaded` regardless so the view's auto-fetch fires
                        // once and does not busy-loop while the list stays empty.
                        let state = match ldk_web_port {
                            Some(p) => fetch_payments(p, filter, page).await,
                            None => PaymentsState {
                                filter,
                                page,
                                loaded: true,
                                error: Some("Payment history unavailable (LDK endpoint unreachable)".to_string()),
                                ..Default::default()
                            },
                        };
                        let _ = event_tx.send(Event::PaymentsUpdate(state));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::FetchPaymentsSummary) => {
                        let summary = match ldk_web_port {
                            Some(p) => fetch_payments_summary(p).await,
                            None => None,
                        };
                        let _ = event_tx.send(Event::PaymentsSummaryUpdate(summary));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::FetchLnurlStatus) => {
                        // LNURL routes are served by the MINT HTTP server, not the
                        // cdk-ldk-node admin port — query via the mint client base URL.
                        let state = match client.as_ref() {
                            Some(c) => fetch_lnurl_status(c).await,
                            None => LnurlViewState {
                                loaded: true,
                                error: Some("Mint unavailable (remote tunnel down)".to_string()),
                                ..Default::default()
                            },
                        };
                        let _ = event_tx.send(Event::LnurlUpdate(state));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::FetchLnurlInvoices) => {
                        let invoices = match client.as_ref() {
                            Some(c) => fetch_lnurl_invoices(c).await,
                            None => Vec::new(),
                        };
                        let _ = event_tx.send(Event::LnurlInvoicesUpdate(invoices));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::SendOnchain { address, amount_sats }) => {
                        let result = match ldk_web_port {
                            Some(p) => handle_send_onchain(p, &address, amount_sats).await,
                            None => ldk_unavailable(),
                        };
                        send_ldk_result(client.as_ref(), ldk_web_port, mint_http_display, &token_path, &event_tx, &ctx, result).await;
                    }
                    Some(WalletCommand::FetchPeers) => {
                        let peers = match ldk_web_port {
                            Some(p) => fetch_peers(p).await,
                            None => Vec::new(),
                        };
                        let _ = event_tx.send(Event::PeersUpdate(peers));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::BoltzGetInfo) => {
                        if let Some(c) = client.as_ref() {
                            handle_boltz_get_info(c, &event_tx, &ctx).await;
                        } else {
                            send_mint_unavailable(&event_tx, &ctx);
                        }
                    }
                    Some(WalletCommand::BoltzListSwaps) => {
                        if let Some(c) = client.as_ref() {
                            handle_boltz_list_swaps(c, &event_tx, &ctx).await;
                        } else {
                            send_mint_unavailable(&event_tx, &ctx);
                        }
                    }
                    Some(WalletCommand::BoltzCreateReverse { amount_sats }) => {
                        if let Some(c) = client.as_ref() {
                            handle_boltz_create_reverse(c, &event_tx, &ctx, amount_sats).await;
                        } else {
                            send_mint_unavailable(&event_tx, &ctx);
                        }
                    }
                    Some(WalletCommand::BoltzCreateSubmarine { invoice }) => {
                        if let Some(c) = client.as_ref() {
                            handle_boltz_create_submarine(c, &event_tx, &ctx, &invoice).await;
                        } else {
                            send_mint_unavailable(&event_tx, &ctx);
                        }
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

/// Error result for a Lightning action when the mint's LDK endpoint is
/// unavailable (remote and its tunnel is down).
fn ldk_unavailable() -> LdkActionResult {
    LdkActionResult::Error("Lightning unavailable (remote mint tunnel down)".to_string())
}

/// Emit a Boltz error when the mint client is unavailable.
fn send_mint_unavailable(event_tx: &Sender<Event>, ctx: &egui::Context) {
    let _ = event_tx.send(Event::BoltzError(
        "Mint unavailable (remote tunnel down)".to_string(),
    ));
    ctx.request_repaint();
}

/// Fetch current wallet state from the mint and local token store.
///
/// When `client` is `None` (the mint is remote and its tunnel is down, or no
/// mint is configured), we serve local-token-store balances only and leave mint-
/// derived fields empty — never falling back to a local mint daemon.
async fn refresh_wallet_state(
    client: Option<&MintClient>,
    ldk_web_port: Option<u16>,
    mint_http_display: Option<u16>,
    token_path: &PathBuf,
) -> WalletState {
    // Load local token store. It is never written from here, so an
    // unreadable store only hides the balance (the file is left untouched).
    let token_store = match TokenStore::load(token_path) {
        Ok(ts) => ts,
        Err(e) => {
            warn!("Could not load token store: {:#}", e);
            TokenStore::default()
        }
    };

    let total_balance = token_store.balance();

    let Some(client) = client else {
        // Mint endpoint unavailable: local balances only.
        let keysets = build_keyset_balances_local(&token_store);
        return WalletState {
            total_balance,
            tranches: tranche_balances(&keysets, None),
            keysets,
            pending_melt: None,
            tranche_config: None,
            node_info: None,
            ldk_action_result: None,
        };
    };

    // Try to get keyset lifecycle info from the mint. The keyset list
    // supplies the unit of local proofs whose keyset has no lifecycle row.
    let keysets = match client.get_keysets_lifecycle().await {
        Ok(lifecycle_infos) => {
            let directory = KeysetDirectory::fetch(client.client(), client.base_url())
                .await
                .map_err(|e| debug!("Could not fetch keysets: {:#}", e))
                .ok();
            build_keyset_balances(&token_store, &lifecycle_infos, directory.as_ref())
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
    let node_info = fetch_node_info(client, ldk_web_port, mint_http_display).await;

    WalletState {
        total_balance,
        tranches: tranche_balances(&keysets, tranche_config.as_ref()),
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
///
/// `ldk_web_port` is the effective (possibly tunneled) LDK web port to query;
/// `mint_http_display` is the mint's REAL HTTP port, used only for the display
/// fields so the UI stays truthful even when the queries go over a tunnel port.
async fn fetch_node_info(
    client: &MintClient,
    ldk_web_port: Option<u16>,
    mint_http_display: Option<u16>,
) -> Option<NodeInfo> {
    let base_url = client.base_url();

    // Fetch /v1/info for basic mint info
    let info: serde_json::Value = match reqwest::Client::new()
        .get(format!("{}/v1/info", base_url))
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        // reqwest does not treat 4xx/5xx as errors, so gate on status explicitly —
        // otherwise an erroring mint yields a half-populated "Unknown" NodeInfo
        // instead of the honest "unavailable" state.
        Ok(resp) if resp.status().is_success() => resp.json().await.unwrap_or_default(),
        Ok(_) => return None,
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

    // Display ports use the REAL mint HTTP port (not the tunnel port), so the UI
    // shows the operator's actual ports.
    let http_port = mint_http_display.unwrap_or(8092);
    let sv2_port = http_port.wrapping_sub(1);

    // Query LDK on the effective web port (tunnel or local); skip if unavailable.
    let (ldk_reachable, ldk_node_id, ldk_channels, ldk_onchain_balance, ldk_ln_balance) =
        match ldk_web_port {
            Some(p) => fetch_ldk_info(p).await,
            // LDK endpoint not available (remote tunnel down): balances UNKNOWN.
            None => (false, None, Vec::new(), 0, 0),
        };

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
        ldk_reachable,
    })
}

/// Attempt to fetch LDK node info from the web management port.
///
/// Returns `(reachable, node_id, channels, onchain_sats, ln_sats)`. `reachable`
/// is true only when the LDK admin API answered successfully at least once — the
/// balances are meaningful only then; otherwise they are unknown, not zero.
async fn fetch_ldk_info(web_port: u16) -> (bool, Option<String>, Vec<ChannelInfo>, u64, u64) {
    let base = format!("http://127.0.0.1:{}", web_port);
    let client = reqwest::Client::new();
    // `reachable` gates whether the displayed sat amounts are trustworthy. It is
    // true ONLY if EVERY critical LDK endpoint answered successfully — so a
    // partial failure (e.g. status OK but balance 500s during node startup, or
    // channels unreachable) shows "unavailable" rather than a misleading "0 sats"
    // / "0 channels" that reads as a drained node.
    let mut reachable = true;

    // cdk-ldk-node GET /api/status -> { node_id, is_running, block_height, ... }
    let node_id = match client
        .get(format!("{}/api/status", base))
        .timeout(Duration::from_secs(2))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            body["node_id"].as_str().map(|s| s.to_string())
        }
        _ => {
            reachable = false;
            None
        }
    };

    // cdk-ldk-node GET /api/wallet/balance ->
    // { total_onchain_balance_sats, spendable_onchain_balance_sats, total_lightning_balance_sats }
    let (onchain_balance, ln_balance) = match client
        .get(format!("{}/api/wallet/balance", base))
        .timeout(Duration::from_secs(2))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            let onchain = body["total_onchain_balance_sats"].as_u64().unwrap_or(0);
            let ln = body["total_lightning_balance_sats"].as_u64().unwrap_or(0);
            (onchain, ln)
        }
        _ => {
            reachable = false;
            (0, 0)
        }
    };

    // cdk-ldk-node GET /api/channels -> { channels: [ ApiChannelInfo ] }.
    // Fields: channel_value_sats, outbound_capacity_msat, inbound_capacity_msat,
    // is_channel_ready (cdk names, distinct from the old /v1/ldk shape).
    let channels = match client
        .get(format!("{}/api/channels", base))
        .timeout(Duration::from_secs(2))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            body["channels"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .map(|ch| {
                            let outbound_msat = ch["outbound_capacity_msat"].as_u64().unwrap_or(0);
                            let inbound_msat = ch["inbound_capacity_msat"].as_u64().unwrap_or(0);
                            ChannelInfo {
                                user_channel_id: ch["user_channel_id"]
                                    .as_str()
                                    .unwrap_or("")
                                    .to_string(),
                                channel_id: ch["channel_id"].as_str().unwrap_or("").to_string(),
                                peer_node_id: ch["counterparty_node_id"]
                                    .as_str()
                                    .unwrap_or("")
                                    .to_string(),
                                capacity_sats: ch["channel_value_sats"].as_u64().unwrap_or(0),
                                local_balance_sats: outbound_msat / 1000,
                                remote_balance_sats: inbound_msat / 1000,
                                inbound_capacity_msat: inbound_msat,
                                is_usable: ch["is_usable"].as_bool().unwrap_or(false),
                                is_ready: ch["is_channel_ready"].as_bool().unwrap_or(false),
                            }
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        _ => {
            reachable = false;
            vec![]
        }
    };

    (reachable, node_id, channels, onchain_balance, ln_balance)
}

/// Build keyset balances by combining local token store with mint lifecycle data.
///
/// Each row carries its keyset's unit: from the lifecycle row, or for
/// keysets without one from the mint's keyset list (`unknown` if neither
/// lists it).
fn build_keyset_balances(
    token_store: &TokenStore,
    lifecycle_infos: &[KeysetLifecycleInfo],
    directory: Option<&KeysetDirectory>,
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
                unit: info.unit.to_ascii_lowercase(),
                balance,
                state,
                tranche_index: info.tranche_index,
                ehash_to_sat_ratio: info.melt_info.as_ref().map(|m| m.ehash_to_sat_ratio),
            });
        }
    }

    // Also include any tokens from keysets not in the lifecycle list
    let known_ids: Vec<&str> = lifecycle_infos
        .iter()
        .map(|i| i.keyset_id.as_str())
        .collect();
    let mut extra_keysets = std::collections::HashMap::<String, u64>::new();
    for proof in &token_store.proofs {
        if !known_ids.contains(&proof.keyset_id.as_str()) {
            *extra_keysets.entry(proof.keyset_id.clone()).or_insert(0) += proof.amount;
        }
    }
    for (keyset_id, balance) in extra_keysets {
        let unit = directory
            .and_then(|d| d.unit_of(&keyset_id))
            .unwrap_or(UNKNOWN_UNIT)
            .to_string();
        balances.push(KeysetBalance {
            tranche_index: ehash_cli::units::tranche_index_of(&unit).unwrap_or(0),
            keyset_id,
            unit,
            balance,
            state: KeysetLifecycle::Active,
            ehash_to_sat_ratio: None,
        });
    }

    balances.sort_by(|a, b| {
        (a.tranche_index, &a.unit, &a.keyset_id).cmp(&(b.tranche_index, &b.unit, &b.keyset_id))
    });
    balances
}

/// Build keyset balances from local token store only (when mint is unreachable).
/// The store keeps no units, so every row is `unknown`.
fn build_keyset_balances_local(token_store: &TokenStore) -> Vec<KeysetBalance> {
    let mut map = std::collections::HashMap::<String, u64>::new();
    for proof in &token_store.proofs {
        *map.entry(proof.keyset_id.clone()).or_insert(0) += proof.amount;
    }

    map.into_iter()
        .map(|(keyset_id, balance)| KeysetBalance {
            keyset_id,
            unit: UNKNOWN_UNIT.to_string(),
            balance,
            state: KeysetLifecycle::Active,
            tranche_index: 0,
            ehash_to_sat_ratio: None,
        })
        .collect()
}

/// Checks that `keyset_id` can be melted and returns its unit: the mint
/// has a Melting lifecycle row for it in an ehash unit, and its keyset
/// list agrees on the unit (the quote must be in the keyset's unit).
fn melt_unit(
    keyset_id: &str,
    lifecycle_infos: &[KeysetLifecycleInfo],
    directory: &KeysetDirectory,
) -> Result<String, String> {
    let info = lifecycle_infos
        .iter()
        .find(|i| i.keyset_id == keyset_id)
        .ok_or_else(|| format!("Mint has no lifecycle record for keyset {}", keyset_id))?;
    if !info.state.eq_ignore_ascii_case("melting") {
        return Err(format!(
            "Keyset {} is {}, only Melting keysets can be melted",
            keyset_id, info.state
        ));
    }
    let unit = info.unit.to_ascii_lowercase();
    if ehash_unit_kind(&unit).is_none() {
        return Err(format!(
            "Keyset {} is not in an ehash unit ({})",
            keyset_id, unit
        ));
    }
    match directory.unit_of(keyset_id) {
        Some(listed) if listed == unit => Ok(unit),
        Some(listed) => Err(format!(
            "Mint lists keyset {} as {} but its lifecycle says {}",
            keyset_id, listed, unit
        )),
        None => Err(format!("Mint does not list keyset {}", keyset_id)),
    }
}

/// Selects proofs of `keyset_id` summing to exactly `amount`. There is no
/// change on melt, so an overpaying selection would burn the overage.
fn select_exact_for_melt(
    token_store: &TokenStore,
    keyset_id: &str,
    amount: u64,
) -> Result<Vec<usize>, String> {
    match select_proofs_for_amount(token_store, keyset_id, amount) {
        Ok((indices, 0)) => Ok(indices),
        Ok((_, overage)) => Err(format!(
            "Cannot select exactly {} ehash; the smallest selection overpays by {} ehash \
             and melt returns no change",
            amount, overage
        )),
        Err(e) => Err(format!("Insufficient balance: {}", e)),
    }
}

/// Handle a melt command: create quote, select proofs, execute melt.
async fn handle_melt(
    client: &MintClient,
    ldk_web_port: Option<u16>,
    mint_http_display: Option<u16>,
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
        tranches: Vec::new(),
        pending_melt: Some(pending),
        tranche_config: None,
        node_info: None,
        ldk_action_result: None,
    }));
    ctx.request_repaint();

    // Step 1: Check the keyset is Melting and find its unit
    let fail = |msg: String| async move {
        error!("{}", msg);
        melt_failed(
            client,
            ldk_web_port,
            mint_http_display,
            token_path,
            event_tx,
            ctx,
            &msg,
        )
        .await;
    };
    let lifecycle_infos = match client.get_keysets_lifecycle().await {
        Ok(infos) => infos,
        Err(e) => return fail(format!("Failed to get keyset lifecycle: {:#}", e)).await,
    };
    let directory = match KeysetDirectory::fetch(client.client(), client.base_url()).await {
        Ok(d) => d,
        Err(e) => return fail(format!("Failed to get keysets: {:#}", e)).await,
    };
    let unit = match melt_unit(&keyset_id, &lifecycle_infos, &directory) {
        Ok(u) => u,
        Err(e) => return fail(e).await,
    };

    // Step 2: Load the token store and check an exact selection exists
    let token_store = match TokenStore::load(token_path) {
        Ok(ts) => ts,
        Err(e) => return fail(format!("Token store error: {:#}", e)).await,
    };
    if let Err(e) = select_exact_for_melt(&token_store, &keyset_id, amount) {
        return fail(e).await;
    }

    // Step 3: Create a melt quote in the keyset's unit
    let quote = match client
        .create_melt_quote_in_unit(&keyset_id, &unit, amount, &invoice)
        .await
    {
        Ok(q) => q,
        Err(e) => return fail(format!("Melt quote failed: {}", e)).await,
    };

    info!(
        quote_id = %quote.quote,
        amount = quote.amount,
        fee_reserve = quote.fee_reserve,
        "Melt quote created"
    );

    // Step 4: Select proofs for exactly what the quote asks
    let total_needed = quote.amount + quote.fee_reserve;
    let proof_indices = match select_exact_for_melt(&token_store, &keyset_id, total_needed) {
        Ok(indices) => indices,
        Err(e) => return fail(e).await,
    };

    // Convert selected proofs to melt format
    let proofs_for_melt: Vec<_> = proof_indices
        .iter()
        .map(|&idx| stored_proof_to_melt(&token_store.proofs[idx]))
        .collect();

    // Step 5: Execute the melt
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
            if let Err(e) = TokenStore::with_locked(token_path, |s| {
                s.remove_proofs(&spent_secrets);
                Ok(())
            }) {
                error!("Failed to save token store after melt: {:#}", e);
                send_melt_error(
                    event_tx,
                    ctx,
                    &format!(
                        "Melt paid, but the spent proofs could not be removed from the wallet \
                         ({:#}); the balance overstates what can be spent.",
                        e
                    ),
                );
            }

            // Refresh and send updated state
            let state =
                refresh_wallet_state(Some(client), ldk_web_port, mint_http_display, token_path)
                    .await;
            let _ = event_tx.send(Event::WalletUpdate(state));
            ctx.request_repaint();
        }
        Err(e) => fail(format!("Melt failed: {}", e)).await,
    }
}

/// Reports a failed melt and sends fresh wallet state, clearing the
/// pending-melt placeholder (zero balance) sent when the melt started.
async fn melt_failed(
    client: &MintClient,
    ldk_web_port: Option<u16>,
    mint_http_display: Option<u16>,
    token_path: &PathBuf,
    event_tx: &Sender<Event>,
    ctx: &egui::Context,
    msg: &str,
) {
    send_melt_error(event_tx, ctx, msg);
    let state =
        refresh_wallet_state(Some(client), ldk_web_port, mint_http_display, token_path).await;
    let _ = event_tx.send(Event::WalletUpdate(state));
    ctx.request_repaint();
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
    client: Option<&MintClient>,
    ldk_web_port: Option<u16>,
    mint_http_display: Option<u16>,
    token_path: &PathBuf,
    event_tx: &Sender<Event>,
    ctx: &egui::Context,
    result: LdkActionResult,
) {
    let mut state = refresh_wallet_state(client, ldk_web_port, mint_http_display, token_path).await;
    state.ldk_action_result = Some(result);
    let _ = event_tx.send(Event::WalletUpdate(state));
    ctx.request_repaint();
}

async fn handle_ldk_connect(web_port: u16, node_id: &str, address: &str) -> LdkActionResult {
    let url = format!("http://127.0.0.1:{}/api/peers/connect", web_port);
    // cdk-ldk-node expects a single "peer" field: "pubkey@host:port".
    let body = serde_json::json!({ "peer": format!("{}@{}", node_id, address) });

    match reqwest::Client::new()
        .post(&url)
        .json(&body)
        .timeout(Duration::from_secs(10))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => LdkActionResult::Success(format!(
            "Connected to {}",
            &node_id[..12.min(node_id.len())]
        )),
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
    let client = reqwest::Client::new();
    // cdk-ldk-node's /api/channels/open opens to an ALREADY-CONNECTED peer
    // (it looks the address up from connected peers), so connect first.
    let connect_url = format!("http://127.0.0.1:{}/api/peers/connect", web_port);
    match client
        .post(&connect_url)
        .json(&serde_json::json!({ "peer": format!("{}@{}", node_id, address) }))
        .timeout(Duration::from_secs(10))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {}
        Ok(resp) => {
            let text = resp.text().await.unwrap_or_default();
            return LdkActionResult::Error(format!("Connect (for open) failed: {}", text));
        }
        Err(e) => {
            return LdkActionResult::Error(format!("Connect (for open) failed: {}", e));
        }
    }

    let url = format!("http://127.0.0.1:{}/api/channels/open", web_port);
    let mut body = serde_json::json!({
        "node_id": node_id,
        "amount_sats": amount_sats,
    });
    if let Some(push) = push_msat {
        body["push_msat"] = serde_json::json!(push);
    }

    match client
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
    let url = format!("http://127.0.0.1:{}/api/channels/close", web_port);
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
    let url = format!("http://127.0.0.1:{}/api/wallet/address", web_port);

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
    // cdk-ldk-node GET /api/payments?page=&per_page=&filter= (1-indexed page).
    // All filters (direction AND failed-status) are applied SERVER-side, so the
    // returned rows and total_count agree and pagination is exact.
    let server_filter = match filter {
        PaymentFilter::Inbound => "incoming",
        PaymentFilter::Outbound => "outgoing",
        PaymentFilter::Failed => "failed",
        PaymentFilter::All => "all",
    };
    let url = format!(
        "http://127.0.0.1:{}/api/payments?page={}&per_page=25&filter={}",
        web_port,
        page + 1,
        server_filter
    );

    match reqwest::Client::new()
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            let entries: Vec<PaymentEntry> = body["payments"]
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(|p| PaymentEntry {
                    payment_id: p["id"].as_str().unwrap_or("").to_string(),
                    direction: p["direction"].as_str().unwrap_or("").to_string(),
                    amount_msat: p["amount_msat"].as_u64(),
                    status: p["status"].as_str().unwrap_or("").to_string(),
                    kind: String::new(), // cdk /api/payments does not expose a kind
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
                loaded: true,
                error: None,
            }
        }
        _ => PaymentsState {
            entries: vec![],
            summary: None,
            filter,
            page,
            total_count: 0,
            loading: false,
            loaded: true,
            error: Some("Payment history unavailable (LDK endpoint unreachable)".to_string()),
        },
    }
}

async fn fetch_payments_summary(web_port: u16) -> Option<PaymentsSummary> {
    // cdk-ldk-node GET /api/payments/summary ->
    // { total_sent_sats, total_received_sats, count }. It has no 24h split, so
    // those fields are reported 0 (all-time totals are converted sats->msat).
    let url = format!("http://127.0.0.1:{}/api/payments/summary", web_port);

    match reqwest::Client::new()
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            let sent_sats = body["total_sent_sats"].as_u64().unwrap_or(0);
            let received_sats = body["total_received_sats"].as_u64().unwrap_or(0);
            Some(PaymentsSummary {
                inbound_24h_msat: 0,
                outbound_24h_msat: 0,
                total_inbound_msat: received_sats.saturating_mul(1000),
                total_outbound_msat: sent_sats.saturating_mul(1000),
                total_count: body["count"].as_u64().unwrap_or(0) as usize,
            })
        }
        _ => None,
    }
}

async fn fetch_lnurl_status(client: &MintClient) -> LnurlViewState {
    // LNURL management routes (/v1/lnurl/*) are mounted on the MINT HTTP server,
    // NOT the cdk-ldk-node admin web server (which only serves /api/*). Query the
    // mint base URL, mirroring the Boltz handlers.
    let url = format!("{}/v1/lnurl/status", client.base_url());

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
                loaded: true,
                error: None,
            }
        }
        Ok(resp) => LnurlViewState {
            loaded: true,
            error: Some(format!("LNURL status unavailable (HTTP {})", resp.status())),
            ..Default::default()
        },
        Err(e) => LnurlViewState {
            loaded: true,
            error: Some(format!("LNURL status unavailable: {}", e)),
            ..Default::default()
        },
    }
}

async fn fetch_lnurl_invoices(client: &MintClient) -> Vec<LnurlInvoiceEntry> {
    let url = format!("{}/v1/lnurl/invoices?limit=50", client.base_url());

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
    let url = format!("http://127.0.0.1:{}/api/wallet/send", web_port);
    let body = serde_json::json!({ "address": address, "amount_sats": amount_sats });

    match reqwest::Client::new()
        .post(&url)
        .json(&body)
        .timeout(Duration::from_secs(10))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            let txid = body["txid"].as_str().unwrap_or("");
            if txid.is_empty() {
                LdkActionResult::Success(format!("Sent {} sats on-chain", amount_sats))
            } else {
                LdkActionResult::Success(format!(
                    "Sent {} sats on-chain (txid {}…)",
                    amount_sats,
                    &txid[..txid.len().min(12)]
                ))
            }
        }
        Ok(resp) => {
            let text = resp.text().await.unwrap_or_default();
            LdkActionResult::Error(format!("Send failed: {}", text))
        }
        Err(e) => LdkActionResult::Error(format!("Send failed: {}", e)),
    }
}

async fn fetch_peers(web_port: u16) -> Vec<PeerInfo> {
    // cdk-ldk-node GET /api/peers -> bare array [{ node_id, address, is_connected }].
    let url = format!("http://127.0.0.1:{}/api/peers", web_port);

    match reqwest::Client::new()
        .get(&url)
        .timeout(Duration::from_secs(3))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            body.as_array()
                .or_else(|| body["peers"].as_array())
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

async fn handle_boltz_get_info(client: &MintClient, event_tx: &Sender<Event>, ctx: &egui::Context) {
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
            let _ = event_tx.send(Event::BoltzError(format!(
                "Reverse swap failed ({status}): {msg}"
            )));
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
            let _ = event_tx.send(Event::BoltzError(format!(
                "Submarine swap failed ({status}): {msg}"
            )));
            ctx.request_repaint();
        }
        Err(e) => {
            let _ = event_tx.send(Event::BoltzError(format!("Network error: {e}")));
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ehash_cli::melt::MeltInfo;
    use ehash_cli::mint::{KeysetInfo, KeysetsResponse};
    use ehash_cli::StoredProof;

    fn lifecycle(id: &str, unit: &str, state: &str, tranche_index: usize) -> KeysetLifecycleInfo {
        KeysetLifecycleInfo {
            keyset_id: id.to_string(),
            unit: unit.to_string(),
            state: state.to_string(),
            tranche_index,
            total_issued_ehash: 0,
            outstanding_ehash: None,
            redeemed_ehash: 0,
            melt_info: (state == "Melting").then(|| MeltInfo {
                ehash_to_sat_ratio: 0.5,
                available_sats: 0,
                remaining_sats: 0,
                min_melt_sats: 0,
                entered_at_height: 0,
                expires_at_height: 0,
                bucketed_keysets: Vec::new(),
            }),
            block_hash: None,
        }
    }

    // Valid v1 keyset IDs, so the directory parses them.
    const KS_T0_OLD: &str = "0001000000000001";
    const KS_T0: &str = "0002000000000002";
    const KS_T1: &str = "0003000000000003";
    const KS_EXTRA: &str = "0004000000000004";

    fn directory(entries: &[(&str, &str, bool)]) -> KeysetDirectory {
        KeysetDirectory::from_response(&KeysetsResponse {
            keysets: entries
                .iter()
                .map(|(id, unit, active)| KeysetInfo {
                    id: id.to_string(),
                    unit: unit.to_string(),
                    active: *active,
                    final_expiry: None,
                })
                .collect(),
        })
        .unwrap()
    }

    fn store(proofs: &[(&str, u64)]) -> TokenStore {
        let mut ts = TokenStore::default();
        for (i, (id, amount)) in proofs.iter().enumerate() {
            ts.proofs.push(StoredProof {
                amount: *amount,
                keyset_id: id.to_string(),
                secret: format!("s{i}"),
                c: "c".into(),
                mint_url: "m".into(),
            });
        }
        ts
    }

    #[test]
    fn keyset_balances_carry_units() {
        let ts = store(&[(KS_T0_OLD, 4), (KS_T0, 8), (KS_T1, 1), (KS_EXTRA, 2)]);
        let infos = [
            lifecycle(KS_T0_OLD, "ehash-t0", "Melting", 0),
            lifecycle(KS_T0, "ehash-t0", "Active", 0),
            lifecycle(KS_T1, "ehash-t1", "Active", 1),
        ];
        let dir = directory(&[(KS_EXTRA, "ehash-t1", false)]);
        let got = build_keyset_balances(&ts, &infos, Some(&dir));
        let old = got.iter().find(|k| k.keyset_id == KS_T0_OLD).unwrap();
        assert_eq!(old.unit, "ehash-t0");
        assert_eq!(old.ehash_to_sat_ratio, Some(0.5));
        let extra = got.iter().find(|k| k.keyset_id == KS_EXTRA).unwrap();
        assert_eq!((extra.unit.as_str(), extra.tranche_index), ("ehash-t1", 1));

        let tranches = tranche_balances(&got, None);
        assert_eq!(tranches.len(), 2);
        assert_eq!((tranches[0].total, tranches[0].melting), (12, 4));
        assert_eq!(tranches[0].estimated_sats, 2);
        assert_eq!(tranches[1].total, 3);
    }

    #[test]
    fn melt_needs_a_melting_keyset_in_its_listed_unit() {
        let infos = [
            lifecycle(KS_T0_OLD, "ehash-t0", "Melting", 0),
            lifecycle(KS_T0, "ehash-t0", "Active", 0),
            lifecycle(KS_T1, "ehash-t1", "Melting", 1),
        ];
        let dir = directory(&[
            (KS_T0_OLD, "ehash-t0", false),
            (KS_T0, "ehash-t0", true),
            (KS_T1, "ehash-t2", false),
        ]);
        assert_eq!(melt_unit(KS_T0_OLD, &infos, &dir).unwrap(), "ehash-t0");
        assert!(melt_unit(KS_T0, &infos, &dir)
            .unwrap_err()
            .contains("Melting"));
        assert!(melt_unit(KS_T1, &infos, &dir)
            .unwrap_err()
            .contains("lists"));
        assert!(melt_unit(KS_EXTRA, &infos, &dir).is_err());
    }

    #[test]
    fn melt_selection_refuses_overage() {
        let ts = store(&[(KS_T0_OLD, 4), (KS_T0_OLD, 8)]);
        assert_eq!(select_exact_for_melt(&ts, KS_T0_OLD, 12).unwrap().len(), 2);
        assert!(select_exact_for_melt(&ts, KS_T0_OLD, 5)
            .unwrap_err()
            .contains("overpays"));
        assert!(select_exact_for_melt(&ts, KS_T0_OLD, 13).is_err());
    }
}
