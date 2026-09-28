//! Wallet background task — polls mint for balance/keysets/tranches every 5s.
//!
//! Handles wallet key management, token minting (NUT-20), send/receive,
//! and melt operations via the Iroh transport layer (no HTTP).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::mpsc::Sender;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{debug, error, info, warn};

use cashu::amount::SplitTarget;
use cashu::dhke::construct_proofs;
use cashu::mint_url::MintUrl;
use cashu::nuts::nut00::{PreMintSecrets, Proof, Token};
use cashu::nuts::nut01::Keys;
use cashu::nuts::nut02::Id as KeysetId;
use cashu::nuts::nut03::SwapRequest;
use cashu::nuts::nut04::MintRequest;
use cashu::nuts::nut09::RestoreResponse;
use cashu::nuts::{CheckStateRequest, CheckStateResponse, CurrencyUnit, State};
use cashu::{Amount, PublicKey};

use ehash_cli::journal::{
    is_mint_rejection, OutgoingToken, PendingKind, PendingOutputs, PENDING_DROP_GRACE_SECS,
};
use ehash_cli::melt::{calculate_meltable_balance, KeysetLifecycleInfo, TrancheConfigResponse};
use ehash_cli::mint::{token_store_path, KeysResponse, KeysetsResponse, StoredProof};
use ehash_cli::units::{
    ehash_unit_kind, plan_send, resolve_send_unit, tranche_index_of, KeysetDirectory, SendPlan,
    UNKNOWN_UNIT,
};
use ehash_cli::wallet::{self, wallet_path, Wallet, WalletLoadError};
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
    /// Send tokens (export as cashuB string) in one unit (`None`: the only
    /// funded unit).
    SendTokens {
        amount: u64,
        memo: Option<String>,
        unit: Option<String>,
    },
    /// Receive tokens (import from cashuB string).
    ReceiveToken { token_str: String },
    /// Preview a melt operation (get sat conversion rate).
    MeltPreview { keyset_id: String, amount: u64 },
    /// Move an unreadable wallet.json aside (kept as a backup) so a key can
    /// be generated or imported.
    QuarantineWallet,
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
    /// wallet.json exists but cannot be read. It may still hold the only
    /// copy of the key, so it must not be replaced by onboarding.
    WalletCorrupt { path: String, error: String },
    /// Token minting succeeded.
    MintSuccess { amount: u64, count: usize },
    /// Token send succeeded.
    SendSuccess { token: String },
    /// Token receive succeeded.
    ReceiveSuccess { amount: u64 },
    /// Melt executed successfully.
    MeltSuccess,
    /// Melt preview result.
    MeltPreviewResult {
        preview: ehash_cli::melt::MeltPreviewResponse,
    },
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
    /// Currency unit of the keyset (`ehash-t{i}`, legacy `ehash`, or
    /// `unknown` when the mint has not listed it yet).
    pub unit: String,
    pub balance: u64,
    pub lifecycle: KeysetLifecycle,
    pub tranche_index: usize,
    /// Block height at which the melt window expires (only set for Melting keysets).
    pub expires_at_height: Option<u64>,
    /// Block height when the keyset entered Melting state.
    pub entered_at_height: Option<u64>,
}

/// Balance of one currency unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitBalanceRow {
    pub unit: String,
    /// Tranche of the unit (`None` for legacy `ehash`).
    pub tranche_index: Option<usize>,
    pub total: u64,
    /// Proofs on the unit's active keyset (these can be split on send).
    pub active: u64,
}

/// Keyset ID -> unit, learned from the mint's `/v1/keysets` by the wallet
/// task and read by the pair service, which works from the local store.
pub type KeysetUnits = Arc<RwLock<HashMap<String, String>>>;

/// Tranche display info.
#[derive(Debug, Clone)]
pub struct TrancheDisplay {
    pub index: usize,
    /// Currency unit of the tranche (`ehash-t{index}`).
    pub unit: String,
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
    /// Balance per unit (empty until the mint's keysets are known).
    pub unit_balances: Vec<UnitBalanceRow>,
    pub tranche_config: Option<TrancheConfig>,
    pub pending_quotes: Vec<PendingQuote>,
    pub loading: bool,
    pub connection_status: ConnectionStatus,
    /// Current Bitcoin block height (estimated from lifecycle data).
    pub current_height: Option<u64>,
    /// Why the local token store could not be read (the balance is unknown).
    pub store_error: Option<String>,
}

impl Default for WalletState {
    fn default() -> Self {
        Self {
            total_balance: 0,
            keysets: Vec::new(),
            unit_balances: Vec::new(),
            tranche_config: None,
            pending_quotes: Vec::new(),
            loading: true,
            connection_status: ConnectionStatus::Connecting,
            current_height: None,
            store_error: None,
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
    keyset_units: KeysetUnits,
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
    let mut wallet: Option<Wallet> = match wallet::load_wallet_checked(&wallet_file_path) {
        Ok(w) => {
            let hpub = w.public_key_hpub();
            info!(hpub = %hpub, "Wallet loaded");
            let _ = event_tx.send(WalletEvent::WalletLoaded { hpub });
            ctx.request_repaint();
            Some(w)
        }
        Err(WalletLoadError::NotFound) => {
            info!("No wallet key found, onboarding required");
            let _ = event_tx.send(WalletEvent::WalletMissing);
            ctx.request_repaint();
            None
        }
        Err(WalletLoadError::Unreadable(e)) => {
            error!("Wallet file is unreadable: {:#}", e);
            let _ = event_tx.send(WalletEvent::WalletCorrupt {
                path: wallet_file_path.display().to_string(),
                error: format!("{:#}", e),
            });
            ctx.request_repaint();
            None
        }
    };

    // Store proofs from any mint/swap whose response was lost last run.
    recover_and_report(transport.as_ref(), &token_path, &event_tx, &ctx).await;

    let mut poll_interval = tokio::time::interval(Duration::from_secs(5));
    poll_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let mut auto_mint_interval = tokio::time::interval(Duration::from_secs(30));
    auto_mint_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            _ = poll_interval.tick() => {
                let state = refresh_wallet_state(transport.as_ref(), &token_path, wallet.as_ref(), Some(&keyset_units)).await;
                let _ = event_tx.send(WalletEvent::StateUpdate(state));
                ctx.request_repaint();
            }
            _ = auto_mint_interval.tick() => {
                if let Some(ref w) = wallet {
                    handle_auto_mint(transport.as_ref(), &token_path, w, &event_tx, &ctx).await;
                }
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some(WalletCommand::RefreshBalance) => {
                        debug!("Manual wallet refresh requested");
                        let state = refresh_wallet_state(transport.as_ref(), &token_path, wallet.as_ref(), Some(&keyset_units)).await;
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
                            handle_mint_all(transport.as_ref(), &token_path, w, &event_tx, &ctx).await;
                        } else {
                            let _ = event_tx.send(WalletEvent::Error("Wallet not initialized".to_string()));
                            ctx.request_repaint();
                        }
                    }
                    Some(WalletCommand::MintQuote { quote_id }) => {
                        if let Some(ref w) = wallet {
                            handle_mint_quote(transport.as_ref(), &token_path, w, &quote_id, &event_tx, &ctx).await;
                        } else {
                            let _ = event_tx.send(WalletEvent::Error("Wallet not initialized".to_string()));
                            ctx.request_repaint();
                        }
                    }
                    Some(WalletCommand::SendTokens { amount, memo, unit }) => {
                        handle_send(transport.as_ref(), &token_path, amount, memo, unit, &event_tx, &ctx).await;
                    }
                    Some(WalletCommand::ReceiveToken { token_str }) => {
                        handle_receive(transport.as_ref(), &token_path, &token_str, &event_tx, &ctx).await;
                    }
                    Some(WalletCommand::MeltPreview { keyset_id, amount }) => {
                        handle_melt_preview(transport.as_ref(), &event_tx, &ctx, keyset_id, amount).await;
                    }
                    Some(WalletCommand::QuarantineWallet) => {
                        match wallet::quarantine_wallet(&wallet_file_path) {
                            Ok(backup) => {
                                warn!(backup = %backup.display(), "Unreadable wallet moved aside");
                                let _ = event_tx.send(WalletEvent::WalletMissing);
                            }
                            Err(e) => {
                                let _ = event_tx.send(WalletEvent::Error(format!(
                                    "Failed to move the wallet file aside: {:#}",
                                    e
                                )));
                            }
                        }
                        ctx.request_repaint();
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

// ---------------------------------------------------------------------------
// Transport-based minting helpers (replaces MintRedeemer)
// ---------------------------------------------------------------------------

/// The mint's keyset directory (keyset -> unit, active) via transport.
async fn transport_keyset_directory(
    transport: &dyn MintTransportClient,
) -> Result<KeysetDirectory, String> {
    let keysets_json = transport.get_keysets().await?;
    let resp: KeysetsResponse = serde_json::from_value(keysets_json)
        .map_err(|e| format!("Failed to parse keysets response: {}", e))?;
    KeysetDirectory::from_response(&resp).map_err(|e| format!("{:#}", e))
}

/// The active keyset of `unit` from the mint via transport.
async fn transport_get_ehash_keyset_id(
    transport: &dyn MintTransportClient,
    unit: &str,
) -> Result<KeysetId, String> {
    transport_keyset_directory(transport)
        .await?
        .active_keyset(unit)
        .ok_or_else(|| format!("No active keyset for unit {}", unit))
}

/// Keyset a quote is minted on, with its keys: the active keyset of the
/// quote's unit (CDK refuses outputs in any other unit). Cached per unit.
async fn transport_unit_keys(
    transport: &dyn MintTransportClient,
    unit: &str,
    cache: &mut HashMap<String, (KeysetId, Keys)>,
) -> Result<(KeysetId, Keys), String> {
    if let Some(hit) = cache.get(unit) {
        return Ok(hit.clone());
    }
    let keyset_id = transport_get_ehash_keyset_id(transport, unit).await?;
    let keys = transport_get_keyset_keys(transport, &keyset_id).await?;
    cache.insert(unit.to_string(), (keyset_id, keys.clone()));
    Ok((keyset_id, keys))
}

/// Get keys for a specific keyset via transport.
async fn transport_get_keyset_keys(
    transport: &dyn MintTransportClient,
    keyset_id: &KeysetId,
) -> Result<Keys, String> {
    let keys_json = transport.get_keyset_keys(&keyset_id.to_string()).await?;
    let resp: KeysResponse = serde_json::from_value(keys_json)
        .map_err(|e| format!("Failed to parse keys response: {}", e))?;

    let keyset = resp
        .keysets
        .iter()
        .find(|k| k.id == keyset_id.to_string())
        .ok_or_else(|| "Keyset not found in response".to_string())?;

    let mut keys = BTreeMap::new();
    for (amount_str, pubkey_hex) in &keyset.keys {
        let amount: u64 = amount_str
            .parse()
            .map_err(|e| format!("Invalid amount in keys: {}", e))?;
        let pubkey: PublicKey = pubkey_hex
            .parse()
            .map_err(|e| format!("Invalid pubkey in keys: {}", e))?;
        keys.insert(Amount::from(amount), pubkey);
    }

    Ok(Keys::new(keys))
}

/// Mints a paid quote with its outputs journaled first, and stores the
/// proofs. Returns the amount minted.
///
/// If the response is lost or the store cannot be written, the journal
/// entry survives and [`recover_pending_outputs`] stores the proofs later.
#[allow(clippy::too_many_arguments)]
async fn mint_quote_journaled(
    transport: &dyn MintTransportClient,
    token_path: &Path,
    mint_url: &str,
    quote_id: &str,
    quote_amount: u64,
    keyset_id: KeysetId,
    keys: &Keys,
    wallet: &Wallet,
) -> Result<u64, String> {
    info!(quote_id = %quote_id, amount = quote_amount, "Minting tokens from quote");

    // Generate blinded messages using CDK's PreMintSecrets
    let amount = Amount::from(quote_amount);
    let fee_and_amounts = (0u64, (0..32).map(|x| 2u64.pow(x)).collect::<Vec<_>>()).into();
    let pre_mint = PreMintSecrets::random(keyset_id, amount, &SplitTarget::None, &fee_and_amounts)
        .map_err(|e| format!("Failed to generate PreMintSecrets: {}", e))?;

    debug!("Generated {} blinded messages", pre_mint.len());

    let entry = PendingOutputs::new(
        PendingKind::Mint,
        Some(quote_id.to_string()),
        mint_url,
        vec![],
        &[&pre_mint],
    );
    TokenStore::begin_pending(token_path, &entry)
        .map_err(|e| format!("Failed to journal mint outputs: {:#}", e))?;

    let proofs = match transport_mint_tokens(transport, quote_id, &pre_mint, keys, wallet).await {
        Ok(p) => p,
        Err(e) => {
            if is_mint_rejection(&e) {
                if let Err(de) = TokenStore::drop_pending(token_path, &entry.id) {
                    warn!("Failed to drop rejected mint journal entry: {:#}", de);
                }
            }
            return Err(e);
        }
    };

    let minted: u64 = proofs.iter().map(|p| u64::from(p.amount)).sum();
    let stored: Vec<StoredProof> = proofs
        .iter()
        .map(|p| StoredProof::from_proof(p, mint_url))
        .collect();
    TokenStore::commit_pending(token_path, &entry.id, stored, &[], None).map_err(|e| {
        format!(
            "Minted {} ehash but failed to save the proofs (they are recovered on the next mint): {:#}",
            minted, e
        )
    })?;
    Ok(minted)
}

/// Sends a NUT-20 signed mint request for `pre_mint` and unblinds the result.
async fn transport_mint_tokens(
    transport: &dyn MintTransportClient,
    quote_id: &str,
    pre_mint: &PreMintSecrets,
    keys: &Keys,
    wallet: &Wallet,
) -> Result<Vec<Proof>, String> {
    // Build mint request with NUT-20 signature
    let outputs = pre_mint.blinded_messages();
    let mut request = MintRequest {
        quote: quote_id.to_string(),
        outputs,
        signature: None,
    };

    request
        .sign(&wallet.cashu_secret_key())
        .map_err(|e| format!("Failed to sign mint request: {}", e))?;

    // Send via transport
    let request_json = serde_json::to_value(&request)
        .map_err(|e| format!("Failed to serialize mint request: {}", e))?;

    let response_json = transport.mint_tokens(request_json).await?;

    // Parse response — expect {"signatures": [...]}
    let signatures = response_json
        .get("signatures")
        .ok_or_else(|| "Missing 'signatures' in mint response".to_string())?;
    let blind_sigs: Vec<cashu::nuts::nut00::BlindSignature> =
        serde_json::from_value(signatures.clone())
            .map_err(|e| format!("Failed to parse blind signatures: {}", e))?;

    debug!("Received {} blind signatures", blind_sigs.len());

    // Construct proofs by unblinding
    let proofs = construct_proofs(blind_sigs, pre_mint.rs(), pre_mint.secrets(), keys)
        .map_err(|e| format!("Failed to construct proofs: {}", e))?;

    info!(
        "Minted {} proofs totaling {} ehash",
        proofs.len(),
        proofs.iter().map(|p| u64::from(p.amount)).sum::<u64>()
    );

    Ok(proofs)
}

/// Rebuilds proofs for journaled outputs whose mint/swap response was lost,
/// using the mint's NUT-09 restore. Returns the amount recovered.
///
/// Entries the mint has no signatures for are dropped once they are older
/// than [`PENDING_DROP_GRACE_SECS`] (the request never reached the mint).
async fn recover_pending_outputs(
    transport: &dyn MintTransportClient,
    token_path: &Path,
) -> Result<u64, String> {
    let mint_url = iroh_mint_url(transport);
    let pending = TokenStore::load(token_path)
        .map_err(|e| format!("{:#}", e))?
        .pending;
    let mut keys_cache: HashMap<KeysetId, Keys> = HashMap::new();
    let mut recovered = 0u64;
    for entry in pending.iter().filter(|e| e.mint_url == mint_url) {
        let request = entry.restore_request().map_err(|e| format!("{:#}", e))?;
        let request_json = serde_json::to_value(&request)
            .map_err(|e| format!("Failed to serialize restore request: {}", e))?;
        let response: RestoreResponse =
            serde_json::from_value(transport.restore(request_json).await?)
                .map_err(|e| format!("Failed to parse restore response: {}", e))?;
        if response.signatures.is_empty() {
            if entry.age_secs() >= PENDING_DROP_GRACE_SECS {
                TokenStore::resolve_pending(token_path, &entry.id, None)
                    .map_err(|e| format!("{:#}", e))?;
            }
            continue;
        }
        for id in PendingOutputs::signature_keysets(&response) {
            if let std::collections::hash_map::Entry::Vacant(slot) = keys_cache.entry(id) {
                slot.insert(transport_get_keyset_keys(transport, &id).await?);
            }
        }
        let proofs = entry
            .proofs_from_restore(&response, &keys_cache)
            .map_err(|e| format!("{:#}", e))?;
        recovered += proofs.iter().map(|p| u64::from(p.amount)).sum::<u64>();
        let stored = proofs
            .iter()
            .map(|p| StoredProof::from_proof(p, &entry.mint_url))
            .collect();
        TokenStore::resolve_pending(token_path, &entry.id, Some(stored))
            .map_err(|e| format!("{:#}", e))?;
        info!(entry = %entry.id, kind = ?entry.kind, "Recovered journaled outputs");
    }
    Ok(recovered)
}

/// Runs [`recover_pending_outputs`], logging a failure (the entries stay
/// journaled for the next attempt) and refreshing the UI on success.
async fn recover_and_report(
    transport: &dyn MintTransportClient,
    token_path: &Path,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
) {
    match recover_pending_outputs(transport, token_path).await {
        Ok(0) => {}
        Ok(amount) => {
            info!(amount, "Recovered ehash from interrupted mint/swap");
            let _ = event_tx.send(WalletEvent::MintSuccess { amount, count: 0 });
            ctx.request_repaint();
        }
        Err(e) => debug!("Could not recover pending outputs yet: {}", e),
    }
}

/// Get the iroh:// mint URL for stored proof provenance.
fn iroh_mint_url(transport: &dyn MintTransportClient) -> String {
    let node_id = transport.mint_node_id();
    if node_id.is_empty() {
        "iroh://mint".to_string()
    } else {
        format!("iroh://{}", node_id)
    }
}

// ---------------------------------------------------------------------------
// Wallet state refresh
// ---------------------------------------------------------------------------

/// Fetch current wallet state from the mint and local token store, and
/// publish the mint's keyset units to `keyset_units`.
async fn refresh_wallet_state(
    transport: &dyn MintTransportClient,
    token_path: &PathBuf,
    wallet: Option<&Wallet>,
    keyset_units: Option<&KeysetUnits>,
) -> WalletState {
    // Load local token store. An unreadable store is reported rather than
    // shown as an empty wallet.
    let (token_store, store_error) = match TokenStore::load(token_path) {
        Ok(ts) => (ts, None),
        Err(e) => {
            warn!("Could not load token store: {:#}", e);
            (TokenStore::default(), Some(format!("{:#}", e)))
        }
    };

    let total_balance = token_store.balance();

    // Keyset -> unit map: balances are per unit
    let directory = match transport_keyset_directory(transport).await {
        Ok(d) => Some(d),
        Err(e) => {
            debug!("Could not fetch keysets: {}", e);
            None
        }
    };
    if let (Some(dir), Some(shared)) = (&directory, keyset_units) {
        if let Ok(mut map) = shared.write() {
            for k in dir.ehash_keysets() {
                map.insert(k.id.to_string(), k.unit.clone());
            }
        }
    }
    let unit_balances = directory
        .as_ref()
        .map(|d| build_unit_balances(&token_store, d))
        .unwrap_or_default();

    // Get keyset lifecycle info from the mint — also serves as connectivity check
    let (keysets, mint_reachable, current_height) = match transport.get_keysets_lifecycle().await {
        Ok(lifecycle_infos) => {
            // Estimate current block height from the highest entered_at_height we see.
            // This is a lower bound — the real tip is at or above this.
            let estimated_height = lifecycle_infos
                .iter()
                .filter_map(|i| i.melt_info.as_ref())
                .map(|m| m.entered_at_height)
                .max();
            (
                build_keyset_balances(&token_store, &lifecycle_infos, directory.as_ref()),
                true,
                estimated_height,
            )
        }
        Err(e) => {
            debug!("Could not reach mint for keyset lifecycle: {}", e);
            (
                build_keyset_balances_local(&token_store, directory.as_ref()),
                false,
                None,
            )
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
        match transport
            .query_quotes_by_pubkey(w, None, QuoteState::All)
            .await
        {
            Ok(quotes) => quotes
                .iter()
                .map(|q| PendingQuote {
                    quote_id: q.quote.clone(),
                    amount: q.amount,
                    state: q.state.clone(),
                    created_at: q.created_at.map(|dt| dt.timestamp() as u64).unwrap_or(0),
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
        unit_balances,
        tranche_config,
        pending_quotes,
        loading: false,
        connection_status,
        current_height,
        store_error,
    }
}

/// Convert the CLI tranche response into our internal representation.
fn convert_tranche_config(resp: &TrancheConfigResponse) -> TrancheConfig {
    let tranches = resp
        .tranches
        .iter()
        .map(|t| TrancheDisplay {
            index: t.index,
            unit: if t.unit.is_empty() {
                ehash_cli::units::tranche_unit(t.index)
            } else {
                t.unit.clone()
            },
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

/// Balance per unit, ordered legacy first then by tranche.
fn build_unit_balances(
    token_store: &TokenStore,
    directory: &KeysetDirectory,
) -> Vec<UnitBalanceRow> {
    directory
        .unit_balances(&token_store.proofs)
        .into_iter()
        .map(|(unit, b)| UnitBalanceRow {
            tranche_index: tranche_index_of(&unit),
            unit,
            total: b.total,
            active: b.active,
        })
        .collect()
}

/// Unit of `keyset_id` from the mint's keyset list, or `unknown`.
fn keyset_unit(directory: Option<&KeysetDirectory>, keyset_id: &str) -> String {
    directory
        .and_then(|d| d.unit_of(keyset_id))
        .unwrap_or(UNKNOWN_UNIT)
        .to_string()
}

/// Build keyset balances by combining local token store with mint lifecycle data.
///
/// Each tranche unit has its own active keyset, so every balance, Active
/// included, is the local proofs on that keyset.
fn build_keyset_balances(
    token_store: &TokenStore,
    lifecycle_infos: &[KeysetLifecycleInfo],
    directory: Option<&KeysetDirectory>,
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

        let balance = calculate_meltable_balance(token_store, &info.keyset_id);

        if balance > 0
            || lifecycle == KeysetLifecycle::Active
            || lifecycle == KeysetLifecycle::Melting
        {
            balances.push(KeysetBalance {
                keyset_id: info.keyset_id.clone(),
                unit: info.unit.clone(),
                balance,
                lifecycle,
                tranche_index: info.tranche_index,
                expires_at_height: info.melt_info.as_ref().map(|m| m.expires_at_height),
                entered_at_height: info.melt_info.as_ref().map(|m| m.entered_at_height),
            });
        }
    }

    // Include tokens from keysets not in the lifecycle list (e.g. from prior epochs)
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
        if balance > 0 {
            let unit = keyset_unit(directory, &keyset_id);
            balances.push(KeysetBalance {
                tranche_index: tranche_index_of(&unit).unwrap_or(0),
                unit,
                keyset_id,
                balance,
                lifecycle: KeysetLifecycle::Active,
                expires_at_height: None,
                entered_at_height: None,
            });
        }
    }

    balances
}

/// Build keyset balances from local token store only (when mint is unreachable).
fn build_keyset_balances_local(
    token_store: &TokenStore,
    directory: Option<&KeysetDirectory>,
) -> Vec<KeysetBalance> {
    let mut map = std::collections::HashMap::<String, u64>::new();
    for proof in &token_store.proofs {
        *map.entry(proof.keyset_id.clone()).or_insert(0) += proof.amount;
    }

    map.into_iter()
        .map(|(keyset_id, balance)| {
            let unit = keyset_unit(directory, &keyset_id);
            KeysetBalance {
                tranche_index: tranche_index_of(&unit).unwrap_or(0),
                unit,
                keyset_id,
                balance,
                lifecycle: KeysetLifecycle::Active,
                expires_at_height: None,
                entered_at_height: None,
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Minting handlers (using transport instead of MintRedeemer)
// ---------------------------------------------------------------------------

/// Auto-mint: silently redeem any PAID quotes every 30s.
async fn handle_auto_mint(
    transport: &dyn MintTransportClient,
    token_path: &PathBuf,
    wallet: &Wallet,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
) {
    let quotes = match transport
        .query_quotes_by_pubkey(wallet, None, QuoteState::Paid)
        .await
    {
        Ok(q) => q,
        Err(e) => {
            debug!("Auto-mint: could not fetch quotes: {}", e);
            return;
        }
    };

    // Earlier outputs first: a quote whose response was lost is already
    // ISSUED and only restore can recover it.
    recover_and_report(transport, token_path, event_tx, ctx).await;

    if quotes.is_empty() {
        return;
    }

    let mut keys_cache = HashMap::new();
    let mint_url = iroh_mint_url(transport);
    let mut total_amount = 0u64;
    let mut total_count = 0usize;

    for quote in &quotes {
        let (keyset_id, keys) = match transport_unit_keys(transport, &quote.unit, &mut keys_cache)
            .await
        {
            Ok(k) => k,
            Err(e) => {
                debug!(quote_id = %quote.quote, error = %e, "Auto-mint: failed to get quote keyset");
                continue;
            }
        };
        match mint_quote_journaled(
            transport,
            token_path,
            &mint_url,
            &quote.quote,
            quote.amount,
            keyset_id,
            &keys,
            wallet,
        )
        .await
        {
            Ok(minted) => {
                total_amount += minted;
                total_count += 1;
            }
            Err(e) => {
                warn!(quote_id = %quote.quote, error = %e, "Auto-mint: failed to mint quote");
                // A store that cannot be written affects every quote.
                if !is_mint_rejection(&e) {
                    let _ = event_tx.send(WalletEvent::Error(format!("Auto-mint failed: {}", e)));
                    ctx.request_repaint();
                    break;
                }
            }
        }
    }

    if total_count > 0 {
        info!(
            amount = total_amount,
            count = total_count,
            "Auto-mint: minted tokens"
        );
        let _ = event_tx.send(WalletEvent::MintSuccess {
            amount: total_amount,
            count: total_count,
        });
        let state = refresh_wallet_state(transport, token_path, Some(wallet), None).await;
        let _ = event_tx.send(WalletEvent::StateUpdate(state));
        ctx.request_repaint();
    }
}

/// Handle minting all pending PAID quotes.
async fn handle_mint_all(
    transport: &dyn MintTransportClient,
    token_path: &PathBuf,
    wallet: &Wallet,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
) {
    let quotes = match transport
        .query_quotes_by_pubkey(wallet, None, QuoteState::Paid)
        .await
    {
        Ok(q) => q,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Failed to fetch quotes: {}", e)));
            ctx.request_repaint();
            return;
        }
    };

    recover_and_report(transport, token_path, event_tx, ctx).await;

    if quotes.is_empty() {
        let _ = event_tx.send(WalletEvent::Error("No PAID quotes to mint".to_string()));
        ctx.request_repaint();
        return;
    }

    let mut keys_cache = HashMap::new();
    let mint_url = iroh_mint_url(transport);
    let mut total_amount = 0u64;
    let mut total_count = 0usize;
    let mut last_error = None;

    for quote in &quotes {
        let (keyset_id, keys) =
            match transport_unit_keys(transport, &quote.unit, &mut keys_cache).await {
                Ok(k) => k,
                Err(e) => {
                    warn!(quote_id = %quote.quote, error = %e, "Failed to get quote keyset");
                    last_error = Some(e);
                    continue;
                }
            };
        match mint_quote_journaled(
            transport,
            token_path,
            &mint_url,
            &quote.quote,
            quote.amount,
            keyset_id,
            &keys,
            wallet,
        )
        .await
        {
            Ok(minted) => {
                total_amount += minted;
                total_count += 1;
            }
            Err(e) => {
                warn!(quote_id = %quote.quote, error = %e, "Failed to mint quote");
                last_error = Some(e);
            }
        }
    }

    if total_count > 0 {
        let _ = event_tx.send(WalletEvent::MintSuccess {
            amount: total_amount,
            count: total_count,
        });
    }
    if let Some(e) = last_error {
        let failed = quotes.len() - total_count;
        let _ = event_tx.send(WalletEvent::Error(format!(
            "{} of {} quotes failed to mint: {}",
            failed,
            quotes.len(),
            e
        )));
    }

    // Refresh state
    let state = refresh_wallet_state(transport, token_path, Some(wallet), None).await;
    let _ = event_tx.send(WalletEvent::StateUpdate(state));
    ctx.request_repaint();
}

/// Handle minting a single quote by ID.
async fn handle_mint_quote(
    transport: &dyn MintTransportClient,
    token_path: &PathBuf,
    wallet: &Wallet,
    quote_id: &str,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
) {
    let quotes = match transport
        .query_quotes_by_pubkey(wallet, None, QuoteState::Paid)
        .await
    {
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
            let _ = event_tx.send(WalletEvent::Error(format!(
                "Quote {} not found or not PAID",
                quote_id
            )));
            ctx.request_repaint();
            return;
        }
    };

    let (keyset_id, keys) =
        match transport_unit_keys(transport, &quote.unit, &mut HashMap::new()).await {
            Ok(k) => k,
            Err(e) => {
                let _ = event_tx.send(WalletEvent::Error(format!(
                    "Failed to get quote keyset: {}",
                    e
                )));
                ctx.request_repaint();
                return;
            }
        };

    let mint_url = iroh_mint_url(transport);

    match mint_quote_journaled(
        transport,
        token_path,
        &mint_url,
        &quote.quote,
        quote.amount,
        keyset_id,
        &keys,
        wallet,
    )
    .await
    {
        Ok(minted) => {
            let _ = event_tx.send(WalletEvent::MintSuccess {
                amount: minted,
                count: 1,
            });
        }
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Mint failed: {}", e)));
        }
    }

    let state = refresh_wallet_state(transport, token_path, Some(wallet), None).await;
    let _ = event_tx.send(WalletEvent::StateUpdate(state));
    ctx.request_repaint();
}

// ---------------------------------------------------------------------------
// Send/Receive handlers (inlined, using transport.swap())
// ---------------------------------------------------------------------------

/// Handle sending tokens (export as cashuB string).
///
/// A send is in one unit. An exact combination of the unit's proofs goes
/// out as is; otherwise proofs on the unit's active keyset are split by a
/// swap (the mint refuses to swap any other keyset). The result is encoded
/// as a Cashu Token string in that unit.
async fn handle_send(
    transport: &dyn MintTransportClient,
    token_path: &PathBuf,
    amount: u64,
    memo: Option<String>,
    unit: Option<String>,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
) {
    let store = match TokenStore::load(token_path) {
        Ok(s) => s,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!(
                "Failed to load tokens: {:#}",
                e
            )));
            ctx.request_repaint();
            return;
        }
    };

    let balance = store.balance();
    if balance < amount {
        let _ = event_tx.send(WalletEvent::Error(format!(
            "Insufficient balance: have {} ehash, need {} ehash",
            balance, amount
        )));
        ctx.request_repaint();
        return;
    }

    let mint_url_str = iroh_mint_url(transport);
    let directory = match transport_keyset_directory(transport).await {
        Ok(d) => d,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Failed to get keysets: {}", e)));
            ctx.request_repaint();
            return;
        }
    };
    let mint_proofs: Vec<&StoredProof> = store.proofs.iter().collect();
    let plan = resolve_send_unit(unit.as_deref(), &directory.unit_balances(&store.proofs))
        .and_then(|unit| Ok((plan_send(&mint_proofs, &directory, &unit, amount)?, unit)));
    let (plan, unit) = match plan {
        Ok(p) => p,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("{:#}", e)));
            ctx.request_repaint();
            return;
        }
    };
    let (selected_indices, swap) = match plan {
        SendPlan::Exact(idx) => (idx, None),
        SendPlan::Swap {
            inputs,
            total,
            keyset_id,
        } => (inputs, Some((total, keyset_id))),
    };

    // Convert selected stored proofs to Cashu proofs
    let selected_cashu_proofs: Result<Vec<Proof>, String> = selected_indices
        .iter()
        .map(|&idx| stored_proof_to_cashu(&store.proofs[idx]))
        .collect();
    let selected_cashu_proofs = match selected_cashu_proofs {
        Ok(p) => p,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Invalid proof data: {}", e)));
            ctx.request_repaint();
            return;
        }
    };

    let secrets_to_remove: Vec<String> = selected_indices
        .iter()
        .map(|&idx| store.proofs[idx].secret.clone())
        .collect();

    // Determine if swap is needed
    let (send_proofs, change_proofs, pending_id) = match swap {
        // Exact match — no swap needed
        None => (selected_cashu_proofs, vec![], String::new()),
        Some((selected_total, keyset_id)) => {
            let keys = match transport_get_keyset_keys(transport, &keyset_id).await {
                Ok(k) => k,
                Err(e) => {
                    let _ = event_tx.send(WalletEvent::Error(format!("Failed to get keys: {}", e)));
                    ctx.request_repaint();
                    return;
                }
            };
            // Need to swap to split into send + change
            let change_amount = selected_total - amount;
            match transport_swap_for_send(
                transport,
                token_path,
                &mint_url_str,
                selected_cashu_proofs,
                secrets_to_remove.clone(),
                amount,
                change_amount,
                &keyset_id,
                &keys,
            )
            .await
            {
                Ok(result) => result,
                Err(e) => {
                    let _ = event_tx.send(WalletEvent::Error(format!("Swap failed: {}", e)));
                    ctx.request_repaint();
                    return;
                }
            }
        }
    };

    // Build the iroh:// mint URL for the token
    let mint_url = match MintUrl::from_str(&mint_url_str) {
        Ok(u) => u,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Invalid mint URL: {}", e)));
            ctx.request_repaint();
            return;
        }
    };

    // Create the cashu token
    let token = Token::new(
        mint_url,
        send_proofs.clone(),
        memo,
        CurrencyUnit::custom(unit.clone()),
    );

    // Spend the inputs, keep the change and record the token in one atomic
    // write that also clears the swap's journal entry.
    let token_str = token.to_string();
    let change_stored: Vec<StoredProof> = change_proofs
        .iter()
        .map(|p| StoredProof::from_proof(p, &mint_url_str))
        .collect();
    let saved = TokenStore::commit_pending(
        token_path,
        &pending_id,
        change_stored,
        &secrets_to_remove,
        Some(OutgoingToken::new(token_str.clone(), amount, "send")),
    );

    // The token is always shown: after a swap the inputs are spent and the
    // token is the only way to the funds.
    info!(amount, unit = %unit, "Send tokens created");
    let _ = event_tx.send(WalletEvent::SendSuccess { token: token_str });
    if let Err(e) = saved {
        error!("Send: failed to save token store: {:#}", e);
        let _ = event_tx.send(WalletEvent::Error(format!(
            "Token created, but the wallet could not be saved ({:#}). Copy the token now; \
             the spent proofs still show in the balance until the store is fixed.",
            e
        )));
    }
    ctx.request_repaint();
}

/// Swap proofs to get exact send amount and change via transport.
///
/// The outputs are journaled before the swap; the returned entry ID must be
/// passed to [`TokenStore::commit_pending`].
#[allow(clippy::too_many_arguments)]
async fn transport_swap_for_send(
    transport: &dyn MintTransportClient,
    token_path: &Path,
    mint_url: &str,
    input_proofs: Vec<Proof>,
    input_secrets: Vec<String>,
    send_amount: u64,
    change_amount: u64,
    keyset_id: &KeysetId,
    keys: &Keys,
) -> Result<(Vec<Proof>, Vec<Proof>, String), String> {
    let fee_and_amounts = (0u64, (0..32).map(|x| 2u64.pow(x)).collect::<Vec<_>>()).into();

    let send_pre_mint = PreMintSecrets::random(
        *keyset_id,
        Amount::from(send_amount),
        &SplitTarget::None,
        &fee_and_amounts,
    )
    .map_err(|e| format!("Failed to generate send PreMintSecrets: {}", e))?;

    let change_pre_mint = if change_amount > 0 {
        Some(
            PreMintSecrets::random(
                *keyset_id,
                Amount::from(change_amount),
                &SplitTarget::None,
                &fee_and_amounts,
            )
            .map_err(|e| format!("Failed to generate change PreMintSecrets: {}", e))?,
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
        "Swap: {} inputs, {} outputs ({} send + {} change)",
        input_proofs.len(),
        all_outputs.len(),
        send_output_count,
        all_outputs.len() - send_output_count
    );

    // Journal the outputs before the inputs can be spent.
    let premints: Vec<&PreMintSecrets> = std::iter::once(&send_pre_mint)
        .chain(change_pre_mint.as_ref())
        .collect();
    let entry = PendingOutputs::new(PendingKind::Send, None, mint_url, input_secrets, &premints);
    TokenStore::begin_pending(token_path, &entry)
        .map_err(|e| format!("Failed to journal swap outputs: {:#}", e))?;

    // Build swap request
    let request = SwapRequest::new(input_proofs, all_outputs);
    let request_json = serde_json::to_value(&request)
        .map_err(|e| format!("Failed to serialize swap request: {}", e))?;

    let response_json =
        swap_or_drop_pending(transport, token_path, &entry.id, request_json).await?;

    // Parse response — expect {"signatures": [...]}
    let signatures = response_json
        .get("signatures")
        .ok_or_else(|| "Missing 'signatures' in swap response".to_string())?;
    let all_sigs: Vec<cashu::nuts::nut00::BlindSignature> =
        serde_json::from_value(signatures.clone())
            .map_err(|e| format!("Failed to parse swap signatures: {}", e))?;

    // Split into send and change
    let send_sigs: Vec<_> = all_sigs.iter().take(send_output_count).cloned().collect();
    let change_sigs: Vec<_> = all_sigs.iter().skip(send_output_count).cloned().collect();

    // Construct send proofs
    let send_proofs =
        construct_proofs(send_sigs, send_pre_mint.rs(), send_pre_mint.secrets(), keys)
            .map_err(|e| format!("Failed to construct send proofs: {}", e))?;

    // Construct change proofs
    let change_proofs = if let Some(change) = change_pre_mint {
        construct_proofs(change_sigs, change.rs(), change.secrets(), keys)
            .map_err(|e| format!("Failed to construct change proofs: {}", e))?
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

/// Sends a journaled swap, dropping the journal entry if the mint rejects
/// it (nothing was signed).
async fn swap_or_drop_pending(
    transport: &dyn MintTransportClient,
    token_path: &Path,
    pending_id: &str,
    request: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let result = transport.swap(request).await;
    if let Err(ref e) = result {
        if is_mint_rejection(e) {
            if let Err(de) = TokenStore::drop_pending(token_path, pending_id) {
                warn!("Failed to drop rejected swap journal entry: {:#}", de);
            }
        }
    }
    result
}

/// Handle receiving tokens (import from cashuB string and swap for fresh proofs).
async fn handle_receive(
    transport: &dyn MintTransportClient,
    token_path: &PathBuf,
    token_str: &str,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
) {
    // Parse the token
    let token = match Token::from_str(token_str) {
        Ok(t) => t,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!("Invalid token: {}", e)));
            ctx.request_repaint();
            return;
        }
    };

    // Get token value
    let token_value = match token.value() {
        Ok(v) => v,
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(format!(
                "Failed to calculate token value: {}",
                e
            )));
            ctx.request_repaint();
            return;
        }
    };
    let amount: u64 = token_value.into();

    info!("Receiving token: {} ehash", amount);

    match receive_proofs(transport, token_path, &token).await {
        Ok((received, unswapped)) => {
            if unswapped > 0 {
                let _ = event_tx.send(WalletEvent::Error(format!(
                    "{} ehash was on inactive keysets and could not be swapped. It is unspent \
                     now, but the sender can still spend it; melt it soon.",
                    unswapped
                )));
            }
            info!(received, unswapped, "Received ehash");
            let _ = event_tx.send(WalletEvent::ReceiveSuccess { amount: received });
        }
        Err(e) => {
            let _ = event_tx.send(WalletEvent::Error(e));
        }
    }
    ctx.request_repaint();
}

/// Stores the proofs of `token`. Proofs on their unit's active keyset are
/// swapped for fresh ones (journaled); the rest cannot be swapped, so they
/// are checked unspent (NUT-07) and stored as received.
///
/// Returns the amount received and the part of it stored unswapped.
async fn receive_proofs(
    transport: &dyn MintTransportClient,
    token_path: &Path,
    token: &Token,
) -> Result<(u64, u64), String> {
    let directory = transport_keyset_directory(transport).await?;
    let proofs = token
        .proofs(&directory.keyset_infos())
        .map_err(|e| format!("Failed to extract proofs from token: {}", e))?;
    debug!("Token contains {} proofs", proofs.len());

    // Every proof must be on a keyset of an ehash unit this mint lists.
    for p in &proofs {
        let id = p.keyset_id.to_string();
        match directory.unit_of(&id) {
            Some(unit) if ehash_unit_kind(unit).is_some() => {}
            Some(unit) => return Err(format!("Token proof on keyset {} is in unit {}", id, unit)),
            None => {
                return Err(format!(
                    "Token proof on keyset {} the mint does not list",
                    id
                ))
            }
        }
    }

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

    // A spent token is refused before anything is swapped.
    if !unswappable.is_empty() {
        transport_check_unspent(transport, &unswappable).await?;
    }

    let mint_url = iroh_mint_url(transport);
    let mut received = 0u64;
    for (keyset_id, group) in swap_groups {
        let group_amount: u64 = group.iter().map(|p| u64::from(p.amount)).sum();
        let keys = transport_get_keyset_keys(transport, &keyset_id).await?;
        let (fresh_proofs, pending_id) = transport_swap_proofs(
            transport,
            token_path,
            &mint_url,
            group,
            group_amount,
            &keyset_id,
            &keys,
        )
        .await
        .map_err(|e| format!("Swap failed: {}", e))?;

        // Store the fresh proofs, clearing the swap's journal entry
        let stored_proofs: Vec<StoredProof> = fresh_proofs
            .iter()
            .map(|p| StoredProof::from_proof(p, &mint_url))
            .collect();
        TokenStore::commit_pending(token_path, &pending_id, stored_proofs, &[], None).map_err(
            |e| {
                format!(
                    "Received, but failed to save the proofs (they are recovered on the next mint): {:#}",
                    e
                )
            },
        )?;
        received += group_amount;
    }

    let unswapped: u64 = unswappable.iter().map(|p| u64::from(p.amount)).sum();
    if !unswappable.is_empty() {
        let stored: Vec<StoredProof> = unswappable
            .iter()
            .map(|p| StoredProof::from_proof(p, &mint_url))
            .collect();
        TokenStore::with_locked(token_path, |s| {
            s.add_proofs(stored);
            Ok(())
        })
        .map_err(|e| format!("Failed to save the received proofs: {:#}", e))?;
        warn!(unswapped, "Stored proofs on inactive keysets unswapped");
        received += unswapped;
    }

    Ok((received, unswapped))
}

/// Fails unless every proof is unspent (NUT-07 check state).
async fn transport_check_unspent(
    transport: &dyn MintTransportClient,
    proofs: &[Proof],
) -> Result<(), String> {
    let ys = proofs
        .iter()
        .map(|p| p.y().map_err(|e| format!("Invalid proof secret: {}", e)))
        .collect::<Result<Vec<_>, String>>()?;
    let request = serde_json::to_value(CheckStateRequest { ys: ys.clone() })
        .map_err(|e| format!("Failed to serialize checkstate request: {}", e))?;
    let resp: CheckStateResponse = serde_json::from_value(transport.check_state(request).await?)
        .map_err(|e| format!("Failed to parse checkstate response: {}", e))?;
    for y in &ys {
        match resp.states.iter().find(|s| s.y == *y).map(|s| s.state) {
            Some(State::Unspent) => {}
            Some(state) => return Err(format!("Token already used: a proof is {}", state)),
            None => return Err("Mint did not report the state of every proof".to_string()),
        }
    }
    Ok(())
}

/// Swap proofs at the mint to get fresh signatures (anti-double-spend).
///
/// The outputs are journaled before the swap; returns the proofs and the
/// journal entry ID to commit.
async fn transport_swap_proofs(
    transport: &dyn MintTransportClient,
    token_path: &Path,
    mint_url: &str,
    input_proofs: Vec<Proof>,
    amount: u64,
    keyset_id: &KeysetId,
    keys: &Keys,
) -> Result<(Vec<Proof>, String), String> {
    let fee_and_amounts = (0u64, (0..32).map(|x| 2u64.pow(x)).collect::<Vec<_>>()).into();

    let pre_mint = PreMintSecrets::random(
        *keyset_id,
        Amount::from(amount),
        &SplitTarget::None,
        &fee_and_amounts,
    )
    .map_err(|e| format!("Failed to generate PreMintSecrets: {}", e))?;

    let outputs = pre_mint.blinded_messages();

    debug!(
        "Swap: {} input proofs, {} output blinded messages",
        input_proofs.len(),
        outputs.len()
    );

    let entry = PendingOutputs::new(PendingKind::Swap, None, mint_url, vec![], &[&pre_mint]);
    TokenStore::begin_pending(token_path, &entry)
        .map_err(|e| format!("Failed to journal swap outputs: {:#}", e))?;

    let request = SwapRequest::new(input_proofs, outputs);
    let request_json = serde_json::to_value(&request)
        .map_err(|e| format!("Failed to serialize swap request: {}", e))?;

    let response_json =
        swap_or_drop_pending(transport, token_path, &entry.id, request_json).await?;

    let signatures = response_json
        .get("signatures")
        .ok_or_else(|| "Missing 'signatures' in swap response".to_string())?;
    let blind_sigs: Vec<cashu::nuts::nut00::BlindSignature> =
        serde_json::from_value(signatures.clone())
            .map_err(|e| format!("Failed to parse swap signatures: {}", e))?;

    let proofs = construct_proofs(blind_sigs, pre_mint.rs(), pre_mint.secrets(), keys)
        .map_err(|e| format!("Failed to construct proofs: {}", e))?;

    info!(
        "Swap complete: received {} fresh proofs totaling {} ehash",
        proofs.len(),
        proofs.iter().map(|p| u64::from(p.amount)).sum::<u64>()
    );

    Ok((proofs, entry.id))
}

/// Convert a StoredProof to a Cashu Proof.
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

// ---------------------------------------------------------------------------
// Melt handlers (unchanged — already use transport directly)
// ---------------------------------------------------------------------------

/// Selects proofs on `keyset_id` adding up to exactly `amount`. Melts
/// return no change, so an overpaying selection would burn the overage.
fn select_exact_for_melt(
    token_store: &TokenStore,
    keyset_id: &str,
    amount: u64,
) -> Result<Vec<usize>, String> {
    let (indices, overage) = select_proofs_for_amount(token_store, keyset_id, amount)
        .map_err(|e| format!("Insufficient balance: {}", e))?;
    if overage > 0 {
        return Err(format!(
            "Cannot melt exactly {} ehash from keyset {}: the closest combination of its \
             proofs overpays by {} ehash, and melts return no change. Try another amount.",
            amount, keyset_id, overage
        ));
    }
    Ok(indices)
}

/// Handle a melt command: select exact proofs, create quote, execute melt.
async fn handle_melt(
    transport: &dyn MintTransportClient,
    token_path: &PathBuf,
    event_tx: &Sender<WalletEvent>,
    ctx: &egui::Context,
    keyset_id: String,
    amount: u64,
    invoice: String,
) {
    let fail = |msg: String| {
        error!("{}", msg);
        let _ = event_tx.send(WalletEvent::Error(msg));
        ctx.request_repaint();
    };

    // Step 1: Load token store and check an exact selection exists
    let token_store = match TokenStore::load(token_path) {
        Ok(ts) => ts,
        Err(e) => return fail(format!("Token store error: {:#}", e)),
    };
    if let Err(e) = select_exact_for_melt(&token_store, &keyset_id, amount) {
        return fail(e);
    }

    // Step 2: Create a melt quote in the keyset's unit
    let unit = match transport_keyset_directory(transport).await {
        Ok(d) => match d.unit_of(&keyset_id) {
            Some(u) => u.to_string(),
            None => return fail(format!("Mint does not list keyset {}", keyset_id)),
        },
        Err(e) => return fail(format!("Failed to get keysets: {}", e)),
    };
    let quote = match transport
        .create_melt_quote(&keyset_id, &unit, amount, &invoice)
        .await
    {
        Ok(q) => q,
        Err(e) => return fail(format!("Melt quote failed: {}", e)),
    };

    info!(
        quote_id = %quote.quote,
        amount = quote.amount,
        fee_reserve = quote.fee_reserve,
        "Melt quote created"
    );

    // Step 3: Select proofs for exactly what the quote asks
    let total_needed = quote.amount + quote.fee_reserve;
    let proof_indices = match select_exact_for_melt(&token_store, &keyset_id, total_needed) {
        Ok(indices) => indices,
        Err(e) => return fail(e),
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
            let saved = TokenStore::with_locked(token_path, |s| {
                s.remove_proofs(&spent_secrets);
                Ok(())
            });

            // Refresh and send updated state
            let _ = event_tx.send(WalletEvent::MeltSuccess);
            if let Err(e) = saved {
                error!("Failed to save token store after melt: {:#}", e);
                let _ = event_tx.send(WalletEvent::Error(format!(
                    "Melt paid, but the spent proofs could not be removed from the wallet ({:#}); \
                     the balance overstates what can be spent.",
                    e
                )));
            }
            let state = refresh_wallet_state(transport, token_path, None, None).await;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    use async_trait::async_trait;
    use cashu::dhke::sign_message;
    use cashu::nuts::nut00::{BlindSignature, BlindedMessage};
    use cashu::nuts::nut09::RestoreRequest;
    use cashu::SecretKey;
    use ehash_cli::client::Quote;
    use ehash_cli::melt::{
        MeltExecuteResponse, MeltPreviewResponse, MeltQuoteResponse, ProofForMelt,
    };

    /// In-memory mint that signs outputs and can lose its responses.
    struct MockMint {
        keyset_id: KeysetId,
        secrets: BTreeMap<Amount, SecretKey>,
        keys: Keys,
        signed: Mutex<Vec<(BlindedMessage, BlindSignature)>>,
        /// Sign, then fail as if the connection dropped.
        lose_responses: bool,
        /// Called after a swap is signed (e.g. to break the token store).
        after_swap: Option<Box<dyn Fn() + Send + Sync>>,
    }

    impl MockMint {
        fn new(lose_responses: bool) -> Self {
            let mut secrets = BTreeMap::new();
            let mut pubs = BTreeMap::new();
            for i in 0..16 {
                let sk = SecretKey::generate();
                pubs.insert(Amount::from(1u64 << i), sk.public_key());
                secrets.insert(Amount::from(1u64 << i), sk);
            }
            let keys = Keys::new(pubs);
            Self {
                keyset_id: KeysetId::v1_from_keys(&keys),
                secrets,
                keys,
                signed: Mutex::new(Vec::new()),
                lose_responses,
                after_swap: None,
            }
        }

        fn sign(&self, outputs: &[BlindedMessage]) -> Result<serde_json::Value, String> {
            let sigs: Vec<BlindSignature> = outputs
                .iter()
                .map(|b| BlindSignature {
                    amount: b.amount,
                    keyset_id: self.keyset_id,
                    c: sign_message(&self.secrets[&b.amount], &b.blinded_secret).unwrap(),
                    dleq: None,
                })
                .collect();
            let mut signed = self.signed.lock().unwrap();
            signed.extend(outputs.iter().cloned().zip(sigs.iter().cloned()));
            if self.lose_responses {
                return Err("Failed to read response: connection reset".to_string());
            }
            Ok(serde_json::json!({ "signatures": sigs }))
        }

        fn proofs(&self, amount: u64) -> Vec<StoredProof> {
            let fee_and_amounts = (0u64, (0..16).map(|x| 1u64 << x).collect::<Vec<_>>()).into();
            let pre = PreMintSecrets::random(
                self.keyset_id,
                Amount::from(amount),
                &SplitTarget::None,
                &fee_and_amounts,
            )
            .unwrap();
            let sigs = pre
                .blinded_messages()
                .iter()
                .map(|b| BlindSignature {
                    amount: b.amount,
                    keyset_id: self.keyset_id,
                    c: sign_message(&self.secrets[&b.amount], &b.blinded_secret).unwrap(),
                    dleq: None,
                })
                .collect();
            construct_proofs(sigs, pre.rs(), pre.secrets(), &self.keys)
                .unwrap()
                .iter()
                .map(|p| StoredProof::from_proof(p, "iroh://mock"))
                .collect()
        }
    }

    #[async_trait]
    impl MintTransportClient for MockMint {
        async fn get_keysets_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>, String> {
            Err("unused".into())
        }
        async fn get_tranches(&self) -> Result<TrancheConfigResponse, String> {
            Err("unused".into())
        }
        async fn query_quotes_by_pubkey(
            &self,
            _wallet: &Wallet,
            _unit: Option<&str>,
            _state: QuoteState,
        ) -> Result<Vec<Quote>, String> {
            Err("unused".into())
        }
        async fn create_melt_quote(
            &self,
            _keyset_id: &str,
            _unit: &str,
            _amount: u64,
            _invoice: &str,
        ) -> Result<MeltQuoteResponse, String> {
            Err("unused".into())
        }
        async fn execute_melt(
            &self,
            _quote_id: &str,
            _proofs: Vec<ProofForMelt>,
        ) -> Result<MeltExecuteResponse, String> {
            Err("unused".into())
        }
        async fn melt_preview(
            &self,
            _keyset_id: &str,
            _amount: u64,
        ) -> Result<MeltPreviewResponse, String> {
            Err("unused".into())
        }
        async fn get_keysets(&self) -> Result<serde_json::Value, String> {
            Ok(serde_json::json!({ "keysets": [
                { "id": self.keyset_id.to_string(), "unit": "ehash-t0", "active": true }
            ]}))
        }
        async fn get_keyset_keys(&self, keyset_id: &str) -> Result<serde_json::Value, String> {
            assert_eq!(keyset_id, self.keyset_id.to_string());
            let keys: HashMap<String, String> = self
                .keys
                .iter()
                .map(|(a, pk)| (a.to_string(), pk.to_hex()))
                .collect();
            Ok(serde_json::json!({ "keysets": [
                { "id": keyset_id, "unit": "ehash-t0", "keys": keys }
            ]}))
        }
        async fn mint_tokens(
            &self,
            request: serde_json::Value,
        ) -> Result<serde_json::Value, String> {
            let req: MintRequest<String> = serde_json::from_value(request).unwrap();
            self.sign(&req.outputs)
        }
        async fn swap(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
            let req: SwapRequest = serde_json::from_value(request).unwrap();
            let resp = self.sign(req.outputs());
            if let Some(hook) = &self.after_swap {
                hook();
            }
            resp
        }
        async fn get_mint_quote(&self, _quote_id: &str) -> Result<serde_json::Value, String> {
            Err("unused".into())
        }
        async fn check_state(&self, _: serde_json::Value) -> Result<serde_json::Value, String> {
            Err("unused".into())
        }
        async fn restore(&self, request: serde_json::Value) -> Result<serde_json::Value, String> {
            let req: RestoreRequest = serde_json::from_value(request).unwrap();
            let signed = self.signed.lock().unwrap();
            let (outputs, signatures): (Vec<_>, Vec<_>) = signed
                .iter()
                .filter(|(b, _)| req.outputs.contains(b))
                .cloned()
                .unzip();
            Ok(serde_json::json!({ "outputs": outputs, "signatures": signatures }))
        }
        fn mint_node_id(&self) -> &str {
            "mock"
        }
    }

    /// The mint signs a quote but the response never arrives: the quote is
    /// ISSUED, and only the journaled outputs can recover the ehash.
    #[tokio::test]
    async fn lost_mint_response_is_recovered() {
        let dir = tempfile::tempdir().unwrap();
        let token_path = dir.path().join("tokens.json");
        let mint = MockMint::new(true);
        let wallet = Wallet::generate();

        let err = mint_quote_journaled(
            &mint,
            &token_path,
            &iroh_mint_url(&mint),
            "quote-1",
            1000,
            mint.keyset_id,
            &mint.keys,
            &wallet,
        )
        .await
        .unwrap_err();
        assert!(err.contains("connection reset"));
        let store = TokenStore::load(&token_path).unwrap();
        assert_eq!(store.balance(), 0);
        assert_eq!(store.pending.len(), 1);

        let recovered = recover_pending_outputs(&mint, &token_path).await.unwrap();
        assert_eq!(recovered, 1000);
        let store = TokenStore::load(&token_path).unwrap();
        assert_eq!(store.balance(), 1000);
        assert!(store.pending.is_empty());

        // A second pass finds nothing new.
        assert_eq!(
            recover_pending_outputs(&mint, &token_path).await.unwrap(),
            0
        );
        assert_eq!(TokenStore::load(&token_path).unwrap().balance(), 1000);
    }

    /// A mint rejection means nothing was signed: no journal entry is left.
    #[tokio::test]
    async fn rejected_swap_leaves_no_journal_entry() {
        let dir = tempfile::tempdir().unwrap();
        let token_path = dir.path().join("tokens.json");
        let entry = PendingOutputs::new(PendingKind::Swap, None, "iroh://mock", vec![], &[]);
        TokenStore::begin_pending(&token_path, &entry).unwrap();

        // A transport that relays the mint's NUT-00 rejection.
        struct Reject;
        #[async_trait]
        impl MintTransportClient for Reject {
            async fn get_keysets_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>, String> {
                Err("unused".into())
            }
            async fn get_tranches(&self) -> Result<TrancheConfigResponse, String> {
                Err("unused".into())
            }
            async fn query_quotes_by_pubkey(
                &self,
                _: &Wallet,
                _: Option<&str>,
                _: QuoteState,
            ) -> Result<Vec<Quote>, String> {
                Err("unused".into())
            }
            async fn create_melt_quote(
                &self,
                _: &str,
                _: &str,
                _: u64,
                _: &str,
            ) -> Result<MeltQuoteResponse, String> {
                Err("unused".into())
            }
            async fn execute_melt(
                &self,
                _: &str,
                _: Vec<ProofForMelt>,
            ) -> Result<MeltExecuteResponse, String> {
                Err("unused".into())
            }
            async fn melt_preview(&self, _: &str, _: u64) -> Result<MeltPreviewResponse, String> {
                Err("unused".into())
            }
            async fn get_keysets(&self) -> Result<serde_json::Value, String> {
                Err("unused".into())
            }
            async fn get_keyset_keys(&self, _: &str) -> Result<serde_json::Value, String> {
                Err("unused".into())
            }
            async fn mint_tokens(&self, _: serde_json::Value) -> Result<serde_json::Value, String> {
                Err("unused".into())
            }
            async fn swap(&self, _: serde_json::Value) -> Result<serde_json::Value, String> {
                Err("Mint error (11001): Token already spent".into())
            }
            async fn get_mint_quote(&self, _: &str) -> Result<serde_json::Value, String> {
                Err("unused".into())
            }
            async fn check_state(&self, _: serde_json::Value) -> Result<serde_json::Value, String> {
                Err("unused".into())
            }
            async fn restore(&self, _: serde_json::Value) -> Result<serde_json::Value, String> {
                Err("unused".into())
            }
            fn mint_node_id(&self) -> &str {
                "mock"
            }
        }
        let err = swap_or_drop_pending(&Reject, &token_path, &entry.id, serde_json::json!({}))
            .await
            .unwrap_err();
        assert!(is_mint_rejection(&err));
        assert!(TokenStore::load(&token_path).unwrap().pending.is_empty());
    }

    /// The swap spends the inputs; if the store then cannot be saved the
    /// token must still reach the user (it is the only copy of the funds).
    #[tokio::test]
    async fn send_emits_the_token_even_if_the_save_fails() {
        let dir = tempfile::tempdir().unwrap();
        let token_path = dir.path().join("tokens.json");
        let mut mint = MockMint::new(false);
        let mut store = TokenStore::default();
        store.add_proofs(mint.proofs(100));
        store.save(&token_path).unwrap();

        let broken = token_path.clone();
        mint.after_swap = Some(Box::new(move || {
            std::fs::write(&broken, b"{ torn").unwrap();
        }));

        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = egui::Context::default();
        handle_send(&mint, &token_path, 30, None, None, &tx, &ctx).await;

        let events: Vec<WalletEvent> = rx.try_iter().collect();
        let token = events
            .iter()
            .find_map(|e| match e {
                WalletEvent::SendSuccess { token } => Some(token.clone()),
                _ => None,
            })
            .expect("token must be emitted");
        assert_eq!(
            u64::from(Token::from_str(&token).unwrap().value().unwrap()),
            30
        );
        assert!(events
            .iter()
            .any(|e| matches!(e, WalletEvent::Error(m) if m.contains("could not be saved"))));
    }

    /// A successful send records the token and keeps the change.
    #[tokio::test]
    async fn send_records_outgoing_token_and_change() {
        let dir = tempfile::tempdir().unwrap();
        let token_path = dir.path().join("tokens.json");
        let mint = MockMint::new(false);
        let mut store = TokenStore::default();
        store.add_proofs(mint.proofs(100));
        store.save(&token_path).unwrap();

        let (tx, rx) = std::sync::mpsc::channel();
        handle_send(
            &mint,
            &token_path,
            30,
            None,
            None,
            &tx,
            &egui::Context::default(),
        )
        .await;
        assert!(rx
            .try_iter()
            .any(|e| matches!(e, WalletEvent::SendSuccess { .. })));

        let store = TokenStore::load(&token_path).unwrap();
        assert_eq!(store.balance(), 70);
        assert!(store.pending.is_empty());
        assert_eq!(store.outgoing.len(), 1);
        assert_eq!(store.outgoing[0].amount, 30);
    }

    #[test]
    fn melt_selection_refuses_overage() {
        let ks = "00a1b2c3d4e5f601";
        let mut store = TokenStore::default();
        for (amount, secret) in [(8, "a"), (4, "b"), (1, "c")] {
            store.proofs.push(StoredProof {
                amount,
                keyset_id: ks.into(),
                secret: secret.into(),
                c: "02".into(),
                mint_url: "m".into(),
            });
        }
        let mut exact = select_exact_for_melt(&store, ks, 9).unwrap();
        exact.sort();
        assert_eq!(exact, vec![0, 2]);
        // No combination makes 10, and a melt returns no change.
        let err = select_exact_for_melt(&store, ks, 10).unwrap_err();
        assert!(err.contains("overpays"), "{err}");
    }
}
