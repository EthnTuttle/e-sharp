//! Wallet background task — polls mint for balance/keysets/tranches every 5s.
//!
//! Simplified version of hashboard's wallet/task.rs — no LDK/node_info fetching.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{debug, error, info};

use ehash_cli::melt::{calculate_meltable_balance, KeysetLifecycleInfo, TrancheConfigResponse};
use ehash_cli::mint::token_store_path;
use ehash_cli::wallet::wallet_path;
use ehash_cli::{select_proofs_for_amount, stored_proof_to_melt, MintClient, TokenStore};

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
}

/// Tranche display info.
#[derive(Debug, Clone)]
pub struct TrancheDisplay {
    pub index: usize,
    pub tier_label: String,
    pub difficulty_min: u64,
    pub difficulty_max: u64,
    pub payout_multiplier: f64,
}

/// Tranche configuration from the mint.
#[derive(Debug, Clone)]
pub struct TrancheConfig {
    pub tranches: Vec<TrancheDisplay>,
    pub melting_expiry_blocks: u64,
}

/// Aggregate wallet state sent to the UI.
#[derive(Debug, Clone)]
pub struct WalletState {
    pub total_balance: u64,
    pub keysets: Vec<KeysetBalance>,
    pub tranche_config: Option<TrancheConfig>,
    pub loading: bool,
}

impl Default for WalletState {
    fn default() -> Self {
        Self {
            total_balance: 0,
            keysets: Vec::new(),
            tranche_config: None,
            loading: true,
        }
    }
}

/// Runs the wallet background task.
///
/// Periodically polls the mint for keyset lifecycle info and reads the local
/// token store to build wallet state. Also handles melt commands.
pub async fn wallet_task(
    mint_url: String,
    event_tx: Sender<WalletEvent>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<WalletCommand>,
    ctx: egui::Context,
) {
    let client = MintClient::new(&mint_url);

    // Determine token store path
    let token_path = match wallet_path() {
        Ok(wp) => token_store_path(&wp),
        Err(e) => {
            tracing::warn!("Could not determine wallet path, using fallback: {}", e);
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
                let _ = event_tx.send(WalletEvent::StateUpdate(state));
                ctx.request_repaint();
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(WalletCommand::RefreshBalance) => {
                        debug!("Manual wallet refresh requested");
                        let state = refresh_wallet_state(&client, &token_path).await;
                        let _ = event_tx.send(WalletEvent::StateUpdate(state));
                        ctx.request_repaint();
                    }
                    Some(WalletCommand::ExecuteMelt { keyset_id, amount, invoice }) => {
                        info!(keyset_id = %keyset_id, amount, "Executing melt");
                        handle_melt(&client, &token_path, &event_tx, &ctx, keyset_id, amount, invoice).await;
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

    // Get keyset lifecycle info from the mint
    let keysets = match client.get_keysets_lifecycle().await {
        Ok(lifecycle_infos) => build_keyset_balances(&token_store, &lifecycle_infos),
        Err(e) => {
            debug!("Could not reach mint for keyset lifecycle: {}", e);
            build_keyset_balances_local(&token_store)
        }
    };

    // Fetch tranche config
    let tranche_config = match client.get_tranches().await {
        Ok(resp) => Some(convert_tranche_config(&resp)),
        Err(e) => {
            debug!("Could not fetch tranche config: {}", e);
            None
        }
    };

    WalletState {
        total_balance,
        keysets,
        tranche_config,
        loading: false,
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
        })
        .collect();

    TrancheConfig {
        tranches,
        melting_expiry_blocks: resp.global.melting_expiry_blocks,
    }
}

/// Build keyset balances by combining local token store with mint lifecycle data.
fn build_keyset_balances(
    token_store: &TokenStore,
    lifecycle_infos: &[KeysetLifecycleInfo],
) -> Vec<KeysetBalance> {
    let mut balances = Vec::new();

    for info in lifecycle_infos {
        let balance = calculate_meltable_balance(token_store, &info.keyset_id);
        let lifecycle = match info.state.to_lowercase().as_str() {
            "active" => KeysetLifecycle::Active,
            "calculating" => KeysetLifecycle::Calculating,
            "melting" => KeysetLifecycle::Melting,
            "expired" => KeysetLifecycle::Expired,
            _ => KeysetLifecycle::Active,
        };

        if balance > 0 || lifecycle == KeysetLifecycle::Melting {
            balances.push(KeysetBalance {
                keyset_id: info.keyset_id.clone(),
                balance,
                lifecycle,
                tranche_index: info.tranche_index,
            });
        }
    }

    // Include tokens from keysets not in the lifecycle list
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
            lifecycle: KeysetLifecycle::Active,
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
            lifecycle: KeysetLifecycle::Active,
            tranche_index: 0,
        })
        .collect()
}

/// Handle a melt command: create quote, select proofs, execute melt.
async fn handle_melt(
    client: &MintClient,
    token_path: &PathBuf,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
    keyset_id: String,
    amount: u64,
    invoice: String,
) {
    // Step 1: Create a melt quote
    let quote = match client.create_melt_quote(&keyset_id, amount, &invoice).await {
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
            let state = refresh_wallet_state(client, token_path).await;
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
