use std::sync::mpsc;

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use refiner_fire::{ForgeEvent, ForgeView, KeysetPhase, KeysetState, Tier, TrancheInfo, WalletSnapshot};

use crate::translator::TranslatorStatus;
use crate::ui;
use crate::wallet_task::{WalletCommand, WalletEvent, WalletState};

/// Which tab is currently active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Wallet,
    Cashout,
    Tranches,
    Translator,
}

/// Main application state.
pub struct ForgeApp {
    active_tab: ActiveTab,
    wallet_state: WalletState,
    translator_status: TranslatorStatus,
    forge_view: ForgeView,
    previous_balance: Option<u64>,

    /// Receiver for wallet events from the background task.
    event_rx: mpsc::Receiver<WalletEvent>,
    /// Sender for commands to the wallet background task.
    wallet_cmd_tx: tokio_mpsc::UnboundedSender<WalletCommand>,

    /// Tokio runtime handle for the background task.
    _runtime: tokio::runtime::Runtime,
}

impl ForgeApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (event_tx, event_rx) = mpsc::channel();
        let (cmd_tx, cmd_rx) = tokio_mpsc::unbounded_channel();

        let ctx = cc.egui_ctx.clone();

        // Build tokio runtime for background tasks
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("Failed to create tokio runtime");

        // Determine mint URL from config or default
        let mint_url = resolve_mint_url();

        // Spawn wallet background task
        let event_tx_clone = event_tx.clone();
        runtime.spawn(crate::wallet_task::wallet_task(
            mint_url,
            event_tx_clone,
            cmd_rx,
            ctx.clone(),
        ));

        // Spawn translator monitor task
        let event_tx_translator = event_tx;
        runtime.spawn(crate::translator::translator_monitor_task(
            event_tx_translator,
            ctx,
        ));

        Self {
            active_tab: ActiveTab::Wallet,
            wallet_state: WalletState::default(),
            translator_status: TranslatorStatus::default(),
            forge_view: ForgeView::new(),
            previous_balance: None,
            event_rx,
            wallet_cmd_tx: cmd_tx,
            _runtime: runtime,
        }
    }

    /// Drain pending events from background tasks.
    fn process_events(&mut self) {
        while let Ok(event) = self.event_rx.try_recv() {
            match event {
                WalletEvent::StateUpdate(state) => {
                    self.previous_balance = Some(self.wallet_state.total_balance);
                    self.wallet_state = state;
                }
                WalletEvent::TranslatorStatus(status) => {
                    self.translator_status = status;
                }
                WalletEvent::Error(msg) => {
                    tracing::warn!("Wallet error: {}", msg);
                }
            }
        }
    }

    /// Build a WalletSnapshot from current state for the ForgeView widget.
    fn build_snapshot(&self) -> WalletSnapshot {
        let keysets = self
            .wallet_state
            .keysets
            .iter()
            .map(|kb| {
                let phase = match kb.lifecycle {
                    crate::wallet_task::KeysetLifecycle::Active => KeysetPhase::Active,
                    crate::wallet_task::KeysetLifecycle::Calculating => KeysetPhase::Active,
                    crate::wallet_task::KeysetLifecycle::Melting => KeysetPhase::Melting,
                    crate::wallet_task::KeysetLifecycle::Expired => KeysetPhase::Expired,
                };

                let tier = tier_from_index(kb.tranche_index);
                let tranche = match self.wallet_state.tranche_config.as_ref()
                    .and_then(|tc| tc.tranches.get(kb.tranche_index))
                {
                    Some(td) => TrancheInfo {
                        tier,
                        difficulty_min: td.difficulty_min,
                        difficulty_max: td.difficulty_max,
                        payout_multiplier: td.payout_multiplier,
                    },
                    None => TrancheInfo {
                        tier,
                        difficulty_min: 0,
                        difficulty_max: 0,
                        payout_multiplier: 1.0,
                    },
                };

                let melting_expiry_blocks = self.wallet_state.tranche_config
                    .as_ref()
                    .map(|tc| tc.melting_expiry_blocks)
                    .unwrap_or(2016);
                let max_lifetime_secs = melting_expiry_blocks * 600;
                let secs_until_expiry = match phase {
                    KeysetPhase::Expired => 0,
                    _ => max_lifetime_secs,
                };

                KeysetState {
                    keyset_id: kb.keyset_id.clone(),
                    phase,
                    balance: kb.balance,
                    tranche,
                    phase_age_secs: 0,
                    secs_until_expiry,
                    max_lifetime_secs,
                }
            })
            .collect();

        WalletSnapshot {
            total_balance: self.wallet_state.total_balance,
            keysets,
            previous_balance: self.previous_balance,
            loading: self.wallet_state.loading,
        }
    }

    /// Handle ForgeEvents emitted by the refiner-fire widget.
    fn handle_forge_events(&self, events: Vec<ForgeEvent>) {
        for event in events {
            match event {
                ForgeEvent::MeltRequested { keyset_id, amount, invoice } => {
                    let _ = self.wallet_cmd_tx.send(WalletCommand::ExecuteMelt {
                        keyset_id,
                        amount,
                        invoice,
                    });
                }
                ForgeEvent::RefreshRequested => {
                    let _ = self.wallet_cmd_tx.send(WalletCommand::RefreshBalance);
                }
            }
        }
    }
}

impl eframe::App for ForgeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_events();

        egui::TopBottomPanel::top("tab_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.active_tab, ActiveTab::Wallet, "Wallet");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Cashout, "Cashout");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Tranches, "Tranches");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Translator, "Translator");
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            match self.active_tab {
                ActiveTab::Wallet => {
                    let snapshot = self.build_snapshot();
                    let events = self.forge_view.show(ui, &snapshot);
                    self.handle_forge_events(events);
                }
                ActiveTab::Cashout => {
                    ui::cashout_view::render(ui, &self.wallet_state, &self.wallet_cmd_tx);
                }
                ActiveTab::Tranches => {
                    ui::tranches_view::render(ui, &self.wallet_state);
                }
                ActiveTab::Translator => {
                    ui::translator_view::render(ui, &self.translator_status);
                }
            }
        });
    }
}

fn tier_from_index(index: usize) -> Tier {
    match index {
        0 => Tier::Iron,
        1 => Tier::Bronze,
        2 => Tier::Silver,
        3 => Tier::Gold,
        _ => Tier::Firstfruit,
    }
}

/// Resolve mint URL from environment or config file, falling back to localhost default.
fn resolve_mint_url() -> String {
    // Check env var first
    if let Ok(url) = std::env::var("EHASH_MINT_URL") {
        return url;
    }

    // Try reading from config
    if let Ok(config_dir) = ehash_cli::wallet::config_dir() {
        let config_path = config_dir.join("forge.toml");
        if config_path.exists() {
            if let Ok(contents) = std::fs::read_to_string(&config_path) {
                // Simple parse: look for mint_url = "..."
                for line in contents.lines() {
                    let trimmed = line.trim();
                    if trimmed.starts_with("mint_url") {
                        if let Some(val) = trimmed.split('=').nth(1) {
                            let url = val.trim().trim_matches('"').trim_matches('\'');
                            if !url.is_empty() {
                                return url.to_string();
                            }
                        }
                    }
                }
            }
        }
    }

    // Default
    "http://127.0.0.1:8092".to_string()
}
