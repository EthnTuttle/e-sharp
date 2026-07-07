//! Wallet background task — polls mint for balance/keysets/tranches every 5s.
//!
//! Handles wallet key management, token minting (NUT-20), send/receive,
//! and melt operations via the ehash-cli library.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{debug, error, info, warn};

use ehash_cli::melt::{calculate_meltable_balance, KeysetLifecycleInfo, TrancheConfigResponse};
use ehash_cli::mint::{token_store_path, MintRedeemer, StoredProof};
use ehash_cli::wallet::{self, wallet_path, Wallet};
use ehash_cli::{select_proofs_for_amount, stored_proof_to_melt, QuoteState, TokenStore};

use crate::mint_transport::MintTransportClient;
use crate::translator::TranslatorStatus;

/// Commands from the UI to the wallet background task.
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
    /// Generate a new wallet keypair.
    GenerateWallet,
    /// Import a wallet from hex-encoded secret key.
    ImportWallet { hex_key: String },
    /// Mint all pending PAID quotes into tokens.
    MintAllQuotes,
    /// Mint a single quote by ID.
    MintQuote { quote_id: String },
    /// Send tokens (export as cashuB string).
    SendTokens { amount: u64, memo: Option<String> },
    /// Receive tokens (import from cashuB string).
    ReceiveToken { token_str: String },
    /// Preview a melt operation (get sat conversion rate).
    MeltPreview { keyset_id: String, amount: u64 },
}

/// Events sent from the background task to the UI.
#[derive(Debug, Clone)]
pub enum WalletEvent {
    /// Updated wallet state.
    StateUpdate(WalletState),
    /// Translator status update.
    TranslatorStatus(TranslatorStatus),
    /// Error message.
    Error(String),
    /// Wallet key loaded successfully (existing key).
    WalletLoaded { hpub: String },
    /// Wallet key generated — includes secret for backup display.
    WalletGenerated { hpub: String, secret_hex: String },
    /// No wallet key found — onboarding needed.
    WalletMissing,
    /// Token minting succeeded.
    MintSuccess { amount: u64, count: usize },
    /// Token send succeeded.
    SendSuccess { token: String },
    /// Token receive succeeded.
    ReceiveSuccess { amount: u64 },
    /// Melt executed successfully.
    MeltSuccess,
    /// Melt preview result.
    MeltPreviewResult { preview: ehash_cli::melt::MeltPreviewResponse },
}

/// Keyset lifecycle state (mirrors ehash-gui's KeysetLifecycle).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeysetLifecycle {
    Active,
    Calculating,
    Melting,
    Expired,
}

/// Balance info for a single keyset.
#[derive(Debug, Clone)]
pub struct KeysetBalance {
    pub keyset_id: String,
    pub balance: u64,
    pub lifecycle: KeysetLifecycle,
    pub tranche_index: usize,
    /// Block height at which the melt window expires (only set for Melting keysets).
    pub expires_at_height: Option<u64>,
    /// Block height when the keyset entered Melting state.
    pub entered_at_height: Option<u64>,
}

/// Tranche display info.
#[derive(Debug, Clone)]
pub struct TrancheDisplay {
    pub index: usize,
    pub tier_label: String,
    pub difficulty_min: u64,
    pub difficulty_max: u64,
    pub payout_multiplier: f64,
    pub range_fraction: f64,
    pub base_reward: u64,
    pub weight: u64,
}

/// Tranche configuration from the mint.
#[derive(Debug, Clone)]
pub struct TrancheConfig {
    pub tranches: Vec<TrancheDisplay>,
    pub melting_expiry_blocks: u64,
    pub mint_fee_percent: f64,
    pub min_melt_sats: u64,
    pub coinbase_maturity_blocks: u64,
}

/// A quote from the mint (may be in various states).
#[derive(Debug, Clone)]
pub struct PendingQuote {
    pub quote_id: String,
    pub amount: u64,
    pub state: String,
    #[allow(dead_code)]
    pub created_at: u64,
}

/// Connection status for the mint transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionStatus {
    Connected,
    Connecting,
    Disconnected,
}

impl Default for ConnectionStatus {
    fn default() -> Self {
        Self::Connecting
    }
}

/// Aggregate wallet state sent to the UI.
#[derive(Debug, Clone)]
pub struct WalletState {
    pub total_balance: u64,
    pub keysets: Vec<KeysetBalance>,
    pub tranche_config: Option<TrancheConfig>,
    pub pending_quotes: Vec<PendingQuote>,
    pub loading: bool,
    pub connection_status: ConnectionStatus,
    /// Current Bitcoin block height (estimated from lifecycle data).
    pub current_height: Option<u64>,
}

impl Default for WalletState {
    fn default() -> Self {
        Self {
            total_balance: 0,
            keysets: Vec::new(),
            tranche_config: None,
            pending_quotes: Vec::new(),
            loading: true,
            connection_status: ConnectionStatus::Connecting,
            current_height: None,
        }
    }
}

/// Runs the wallet background task.
///
/// Periodically polls the mint for keyset lifecycle info and reads the local
/// token store to build wallet state. Handles wallet key management, minting,
/// send/receive, and melt commands.
pub async fn wallet_task(
    transport: Box<dyn MintTransportClient>,
    event_tx: Sender<WalletEvent>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<WalletCommand>,
    ctx: egui::Context,
) {
    // Determine wallet and token store paths
    let wallet_file_path = match wallet_path() {
        Ok(wp) => wp,
        Err(e) => {
            warn!("Could not determine wallet path, using fallback: {}", e);
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            PathBuf::from(home).join(".ehash").join("wallet.json")
        }
    };
    let token_path = token_store_path(&wallet_file_path);

    // Try to load existing wallet key
    let mut wallet: Option<Wallet> = match wallet::load_wallet_from(&wallet_file_path) {
        Ok(w) => {
            let hpub = w.public_key_hpub();
            info!(hpub = %hpub, "Wallet loaded");
            let _ = event_tx.send(WalletEvent::WalletLoaded { hpub });
            ctx.request_repaint();
            Some(w)
        }
        Err(_) => {
            info!("No wallet key found, onboarding required");
            let _ = event_tx.send(WalletEvent::WalletMissing);
            ctx.request_repaint();
            None
        }
    };

    let mut poll_interval = tokio::time::interval(Duration::from_secs(5));
    poll_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let mut auto_mint_interval = tokio::time::interval(Duration::from_secs(30));
    auto_mint_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            _ = poll_interval.tick() => {
                let state = refresh_wallet_state(transport.as_ref(), &token_path, wallet.as_ref()).await;
                let _ = event_tx.send(WalletEvent::StateUpdate(state));
                ctx.request_repaint();
            }
            _ = auto_mint_interval.tick() => {
                if let Some(ref w) = wallet {
                    let mint_url = transport.mint_url().to_string();
                    handle_auto_mint(transport.as_ref(), &mint_url, &token_path, w, &event_tx, &ctx).await;
                }
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(WalletCommand::RefreshBalance) => {
                        debug!("Manual wallet refresh requested");
                        let state = refresh_wallet_state(transport.as_ref(), &token_path, wallet.as_ref()).await;
                        let _ = event_tx.send(WalletEvent::StateUpdate(state));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::ExecuteMelt { keyset_id, amount, invoice }) => {
                        info!(keyset_id = %keyset_id, amount, "Executing melt");
                        handle_melt(transport.as_ref(), &token_path, &event_tx, &ctx, keyset_id, amount, invoice).await;
                    }
                    Some(WalletCommand::GenerateWallet) => {
                        let w = Wallet::generate();
                        match wallet::save_wallet_to(&w, &wallet_file_path) {
                            Ok(()) => {
                                let hpub = w.public_key_hpub();
                                let secret_hex = hex::encode(w.secret_key().secret_bytes());
                                info!(hpub = %hpub, "Wallet generated");
                                let _ = event_tx.send(WalletEvent::WalletGenerated { hpub, secret_hex });
                                wallet = Some(w);
                            }
                            Err(e) => {
                                let _ = event_tx.send(WalletEvent::Error(format!("Failed to save wallet: {}", e)));
                            }
                        }
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::ImportWallet { hex_key }) => {
                        match Wallet::from_hex(&hex_key) {
                            Ok(w) => match wallet::save_wallet_to(&w, &wallet_file_path) {
                                Ok(()) => {
                                    let hpub = w.public_key_hpub();
                                    info!(hpub = %hpub, "Wallet imported");
                                    let _ = event_tx.send(WalletEvent::WalletLoaded { hpub });
                                    wallet = Some(w);
                                }
                                Err(e) => {
                                    let _ = event_tx.send(WalletEvent::Error(format!("Failed to save wallet: {}", e)));
                                }
                            },
                            Err(e) => {
                                let _ = event_tx.send(WalletEvent::Error(format!("Invalid key: {}", e)));
                            }
                        }
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::MintAllQuotes) => {
                        if let Some(ref w) = wallet {
                            let mint_url = transport.mint_url().to_string();
                            handle_mint_all(transport.as_ref(), &mint_url, &token_path, w, &event_tx, &ctx).await;
                        } else {
                            let _ = event_tx.send(WalletEvent::Error("Wallet not initialized".to_string()));
                            ctx.request_repaint();
                        }
                    }
                    Some(WalletCommand::MintQuote { quote_id }) => {
                        if let Some(ref w) = wallet {
                            let mint_url = transport.mint_url().to_string();
                            handle_mint_quote(transport.as_ref(), &mint_url, &token_path, w, &quote_id, &event_tx, &ctx).await;
                        } else {
                            let _ = event_tx.send(WalletEvent::Error("Wallet not initialized".to_string()));
                            ctx.request_repaint();
                        }
                    }
                    Some(WalletCommand::SendTokens { amount, memo }) => {
                        let mint_url = transport.mint_url().to_string();
                        handle_send(&wallet_file_path, &mint_url, amount, memo, &event_tx, &ctx).await;
                    }
                    Some(WalletCommand::ReceiveToken { token_str }) => {
                        handle_receive(&wallet_file_path, &token_str, &event_tx, &ctx).await;
                    }
                    Some(WalletCommand::MeltPreview { keyset_id, amount }) => {
                        handle_melt_preview(transport.as_ref(), &event_tx, &ctx, keyset_id, amount).await;
                    }
                    None => {
                        info!("Wallet command channel closed, exiting wallet task");
                        return;
                    }
                }
            }
        }
    }
}

/// Fetch current wallet state from the mint and local token store.
async fn refresh_wallet_state(
    transport: &dyn MintTransportClient,
    token_path: &PathBuf,
    wallet: Option<&Wallet>,
) -> WalletState {
    // Load local token store
    let token_store = match TokenStore::load(token_path) {
        Ok(ts) => ts,
        Err(e) => {
            debug!("Could not load token store: {}", e);
            TokenStore::default()
        }
    };

    let total_balance = token_store.balance();

    // Get keyset lifecycle info from the mint — also serves as connectivity check
    let (keysets, mint_reachable, current_height) = match transport.get_keysets_lifecycle().await {
        Ok(lifecycle_infos) => {
            // Estimate current block height from the highest entered_at_height we see.
            // This is a lower bound — the real tip is at or above this.
            let estimated_height = lifecycle_infos.iter()
                .filter_map(|i| i.melt_info.as_ref())
                .map(|m| m.entered_at_height)
                .max();
            (build_keyset_balances(&token_store, &lifecycle_infos), true, estimated_height)
        }
        Err(e) => {
            debug!("Could not reach mint for keyset lifecycle: {}", e);
            (build_keyset_balances_local(&token_store), false, None)
        }
    };

    // Fetch tranche config
    let tranche_config = match transport.get_tranches().await {
        Ok(resp) => Some(convert_tranche_config(&resp)),
        Err(e) => {
            debug!("Could not fetch tranche config: {}", e);
            None
        }
    };

    // Query all quotes (requires wallet for NUT-28 auth)
    let pending_quotes = if let Some(w) = wallet {
        match transport.query_quotes_by_pubkey(w, Some("ehash"), QuoteState::All).await {
            Ok(quotes) => quotes
                .iter()
                .map(|q| PendingQuote {
                    quote_id: q.quote.clone(),
                    amount: q.amount,
                    state: q.state.clone(),
                    created_at: q.created_at
                        .map(|dt| dt.timestamp() as u64)
                        .unwrap_or(0),
                })
                .collect(),
            Err(e) => {
                debug!("Could not query pending quotes: {}", e);
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };

    let connection_status = if mint_reachable {
        ConnectionStatus::Connected
    } else {
        ConnectionStatus::Disconnected
    };

    WalletState {
        total_balance,
        keysets,
        tranche_config,
        pending_quotes,
        loading: false,
        connection_status,
        current_height,
    }
}

/// Convert the CLI tranche response into our internal representation.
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
            range_fraction: t.display.range_fraction,
            base_reward: t.raw.base_reward,
            weight: t.raw.weight,
        })
        .collect();

    TrancheConfig {
        tranches,
        melting_expiry_blocks: resp.global.melting_expiry_blocks,
        mint_fee_percent: resp.global.mint_fee_percent,
        min_melt_sats: resp.global.min_melt_sats,
        coinbase_maturity_blocks: resp.global.coinbase_maturity_blocks,
    }
}

/// Build keyset balances by combining local token store with mint lifecycle data.
fn build_keyset_balances(
    token_store: &TokenStore,
    lifecycle_infos: &[KeysetLifecycleInfo],
) -> Vec<KeysetBalance> {
    let mut balances = Vec::new();

    for info in lifecycle_infos {
        let lifecycle = match info.state.to_lowercase().as_str() {
            "active" => KeysetLifecycle::Active,
            "calculating" => KeysetLifecycle::Calculating,
            "melting" => KeysetLifecycle::Melting,
            "expired" => KeysetLifecycle::Expired,
            _ => KeysetLifecycle::Active,
        };

        // For active keysets, show total_issued_ehash (the lifecycle accounting)
        // rather than token keyset_id matching, since all tokens share one CDK keyset.
        // For melting keysets, use the token balance for that specific keyset_id.
        let balance = if lifecycle == KeysetLifecycle::Active {
            info.total_issued_ehash
        } else {
            calculate_meltable_balance(token_store, &info.keyset_id)
        };

        if balance > 0 || lifecycle == KeysetLifecycle::Active || lifecycle == KeysetLifecycle::Melting {
            balances.push(KeysetBalance {
                keyset_id: info.keyset_id.clone(),
                balance,
                lifecycle,
                tranche_index: info.tranche_index,
                expires_at_height: info.melt_info.as_ref().map(|m| m.expires_at_height),
                entered_at_height: info.melt_info.as_ref().map(|m| m.entered_at_height),
            });
        }
    }

    // Include tokens from keysets not in the lifecycle list (e.g. from prior epochs)
    let known_ids: Vec<&str> = lifecycle_infos.iter().map(|i| i.keyset_id.as_str()).collect();
    let mut extra_keysets = std::collections::HashMap::<String, u64>::new();
    for proof in &token_store.proofs {
        if !known_ids.contains(&proof.keyset_id.as_str()) {
            *extra_keysets.entry(proof.keyset_id.clone()).or_insert(0) += proof.amount;
        }
    }
    for (keyset_id, balance) in extra_keysets {
        if balance > 0 {
            balances.push(KeysetBalance {
                keyset_id,
                balance,
                lifecycle: KeysetLifecycle::Active,
                tranche_index: 0,
                expires_at_height: None,
                entered_at_height: None,
            });
        }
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
            lifecycle: KeysetLifecycle::Active,
            tranche_index: 0,
            expires_at_height: None,
            entered_at_height: None,
        })
        .collect()
}

/// Auto-mint: silently redeem any PAID quotes every 30s.
async fn handle_auto_mint(
    transport: &dyn MintTransportClient,
    mint_url: &str,
    token_path: &PathBuf,
    wallet: &Wallet,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
) {
    let quotes = match transport.query_quotes_by_pubkey(wallet, Some("ehash"), QuoteState::Paid).await {
        Ok(q) => q,
        Err(e) => {
            debug!("Auto-mint: could not fetch quotes: {}", e);
            return;
        }
    };

    if quotes.is_empty() {
        return;
    }

    let redeemer = MintRedeemer::new(mint_url);

    let keyset_id = match redeemer.get_ehash_keyset_id().await {
        Ok(id) => id,
        Err(e) => {
            debug!("Auto-mint: failed to get keyset: {}", e);
            return;
        }
    };

    let keys = match redeemer.get_keyset_keys(&keyset_id).await {
        Ok(k) => k,
        Err(e) => {
            debug!("Auto-mint: failed to get keys: {}", e);
            return;
        }
    };

    let mut total_amount = 0u64;
    let mut total_count = 0usize;
    let mut token_store = TokenStore::load(token_path).unwrap_or_default();

    for quote in &quotes {
        match redeemer.mint_tokens(quote, keyset_id, &keys, wallet).await {
            Ok(proofs) => {
                let minted: u64 = proofs.iter().map(|p| u64::from(p.amount)).sum();
                let stored: Vec<StoredProof> = proofs
                    .iter()
                    .map(|p| StoredProof::from_proof(p, mint_url))
                    .collect();
                token_store.add_proofs(stored);
                total_amount += minted;
                total_count += 1;
            }
            Err(e) => {
                debug!(quote_id = %quote.quote, error = %e, "Auto-mint: failed to mint quote");
            }
        }
    }

    if total_count > 0 {
        if let Err(e) = token_store.save(token_path) {
            error!("Auto-mint: failed to save token store: {}", e);
        }
        info!(amount = total_amount, count = total_count, "Auto-mint: minted tokens");
        let _ = event_tx.send(WalletEvent::MintSuccess { amount: total_amount, count: total_count });
        let state = refresh_wallet_state(transport, token_path, Some(wallet)).await;
        let _ = event_tx.send(WalletEvent::StateUpdate(state));
        ctx.request_repaint();
    }
}

/// Handle minting all pending PAID quotes.
async fn handle_mint_all(
    transport: &dyn MintTransportClient,
    mint_url: &str,
    token_path: &PathBuf,
    wallet: &Wallet,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
) {
    let quotes = match transport.query_quotes_by_pubkey(wallet, Some("ehash"), QuoteState::Paid).await {
        Ok(q) => q,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Failed to fetch quotes: {}", e)));
            ctx.request_repaint();
            return;
        }
    };

    if quotes.is_empty() {
        let _ = event_tx.send(WalletEvent::Error("No PAID quotes to mint".to_string()));
        ctx.request_repaint();
        return;
    }

    let redeemer = MintRedeemer::new(mint_url);

    let keyset_id = match redeemer.get_ehash_keyset_id().await {
        Ok(id) => id,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Failed to get keyset: {}", e)));
            ctx.request_repaint();
            return;
        }
    };

    let keys = match redeemer.get_keyset_keys(&keyset_id).await {
        Ok(k) => k,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Failed to get keys: {}", e)));
            ctx.request_repaint();
            return;
        }
    };

    let mut total_amount = 0u64;
    let mut total_count = 0usize;
    let mut token_store = TokenStore::load(token_path).unwrap_or_default();

    for quote in &quotes {
        match redeemer.mint_tokens(quote, keyset_id, &keys, wallet).await {
            Ok(proofs) => {
                let minted: u64 = proofs.iter().map(|p| u64::from(p.amount)).sum();
                let stored: Vec<StoredProof> = proofs
                    .iter()
                    .map(|p| StoredProof::from_proof(p, mint_url))
                    .collect();
                token_store.add_proofs(stored);
                total_amount += minted;
                total_count += 1;
            }
            Err(e) => {
                warn!(quote_id = %quote.quote, error = %e, "Failed to mint quote");
            }
        }
    }

    if total_count > 0 {
        if let Err(e) = token_store.save(token_path) {
            error!("Failed to save token store after minting: {}", e);
        }
        let _ = event_tx.send(WalletEvent::MintSuccess { amount: total_amount, count: total_count });
    } else {
        let _ = event_tx.send(WalletEvent::Error("All quote minting attempts failed".to_string()));
    }

    // Refresh state
    let state = refresh_wallet_state(transport, token_path, Some(wallet)).await;
    let _ = event_tx.send(WalletEvent::StateUpdate(state));
    ctx.request_repaint();
}

/// Handle minting a single quote by ID.
async fn handle_mint_quote(
    transport: &dyn MintTransportClient,
    mint_url: &str,
    token_path: &PathBuf,
    wallet: &Wallet,
    quote_id: &str,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
) {
    let quotes = match transport.query_quotes_by_pubkey(wallet, Some("ehash"), QuoteState::Paid).await {
        Ok(q) => q,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Failed to fetch quotes: {}", e)));
            ctx.request_repaint();
            return;
        }
    };

    let quote = match quotes.iter().find(|q| q.quote == quote_id) {
        Some(q) => q,
        None => {
            let _ = event_tx.send(WalletEvent::Error(format!("Quote {} not found or not PAID", quote_id)));
            ctx.request_repaint();
            return;
        }
    };

    let redeemer = MintRedeemer::new(mint_url);
    let keyset_id = match redeemer.get_ehash_keyset_id().await {
        Ok(id) => id,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Failed to get keyset: {}", e)));
            ctx.request_repaint();
            return;
        }
    };
    let keys = match redeemer.get_keyset_keys(&keyset_id).await {
        Ok(k) => k,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Failed to get keys: {}", e)));
            ctx.request_repaint();
            return;
        }
    };

    match redeemer.mint_tokens(quote, keyset_id, &keys, wallet).await {
        Ok(proofs) => {
            let minted: u64 = proofs.iter().map(|p| u64::from(p.amount)).sum();
            let mut token_store = TokenStore::load(token_path).unwrap_or_default();
            let stored: Vec<StoredProof> = proofs
                .iter()
                .map(|p| StoredProof::from_proof(p, mint_url))
                .collect();
            token_store.add_proofs(stored);
            if let Err(e) = token_store.save(token_path) {
                error!("Failed to save token store: {}", e);
            }
            let _ = event_tx.send(WalletEvent::MintSuccess { amount: minted, count: 1 });
        }
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Mint failed: {}", e)));
        }
    }

    let state = refresh_wallet_state(transport, token_path, Some(wallet)).await;
    let _ = event_tx.send(WalletEvent::StateUpdate(state));
    ctx.request_repaint();
}

/// Handle sending tokens (export as cashuB string).
async fn handle_send(
    wallet_file_path: &PathBuf,
    mint_url: &str,
    amount: u64,
    memo: Option<String>,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
) {
    match ehash_cli::send::execute(wallet_file_path, amount, memo, Some(mint_url)).await {
        Ok(token) => {
            info!(amount, "Send tokens created");
            let _ = event_tx.send(WalletEvent::SendSuccess { token });
        }
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Send failed: {}", e)));
        }
    }
    ctx.request_repaint();
}

/// Handle receiving tokens (import from cashuB string).
async fn handle_receive(
    wallet_file_path: &PathBuf,
    token_str: &str,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
) {
    match ehash_cli::receive::execute(wallet_file_path, token_str).await {
        Ok(amount) => {
            info!(amount, "Tokens received");
            let _ = event_tx.send(WalletEvent::ReceiveSuccess { amount });
        }
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Receive failed: {}", e)));
        }
    }
    ctx.request_repaint();
}

/// Handle a melt command: create quote, select proofs, execute melt.
async fn handle_melt(
    transport: &dyn MintTransportClient,
    token_path: &PathBuf,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
    keyset_id: String,
    amount: u64,
    invoice: String,
) {
    // Step 1: Create a melt quote
    let quote = match transport.create_melt_quote(&keyset_id, amount, &invoice).await {
        Ok(q) => q,
        Err(e) => {
            error!("Failed to create melt quote: {}", e);
            let _ = event_tx.send(WalletEvent::Error(format!("Melt quote failed: {}", e)));
            ctx.request_repaint();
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
            let _ = event_tx.send(WalletEvent::Error(format!("Token store error: {}", e)));
            ctx.request_repaint();
            return;
        }
    };

    let total_needed = quote.amount + quote.fee_reserve;
    let (proof_indices, _overage) =
        match select_proofs_for_amount(&token_store, &keyset_id, total_needed) {
            Ok(result) => result,
            Err(e) => {
                error!("Insufficient proofs for melt: {}", e);
                let _ =
                    event_tx.send(WalletEvent::Error(format!("Insufficient balance: {}", e)));
                ctx.request_repaint();
                return;
            }
        };

    // Convert selected proofs to melt format
    let proofs_for_melt: Vec<_> = proof_indices
        .iter()
        .map(|&idx| stored_proof_to_melt(&token_store.proofs[idx]))
        .collect();

    // Step 3: Execute the melt
    match transport.execute_melt(&quote.quote, proofs_for_melt).await {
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
            let _ = event_tx.send(WalletEvent::MeltSuccess);
            let state = refresh_wallet_state(transport, token_path, None).await;
            let _ = event_tx.send(WalletEvent::StateUpdate(state));
            ctx.request_repaint();
        }
        Err(e) => {
            error!("Melt execution failed: {}", e);
            let _ = event_tx.send(WalletEvent::Error(format!("Melt failed: {}", e)));
            ctx.request_repaint();
        }
    }
}

/// Handle melt preview request.
async fn handle_melt_preview(
    transport: &dyn MintTransportClient,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
    keyset_id: String,
    amount: u64,
) {
    match transport.melt_preview(&keyset_id, amount).await {
        Ok(preview) => {
            let _ = event_tx.send(WalletEvent::MeltPreviewResult { preview });
        }
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Preview failed: {}", e)));
        }
    }
    ctx.request_repaint();
}
