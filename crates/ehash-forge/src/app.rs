use std::sync::{mpsc, Arc};

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use refiner_fire::{
    ForgeEvent, ForgeView, KeysetPhase, KeysetState, Tier, TrancheInfo, WalletSnapshot,
};

use crate::config::ForgeConfig;
use crate::mint_transport::{HttpMintTransport, IrohMintTransport, MintTransportClient};
use crate::translator::TranslatorStatus;
use crate::ui;
use crate::ui::cashout_view::MeltForm;
use crate::ui::onboarding_view::OnboardingForm;
use crate::ui::pair_view::PairForm;
use crate::ui::receive_view::ReceiveForm;
use crate::ui::send_view::SendForm;
use crate::ui::settings_view::SettingsForm;
use crate::ui::translator_view::TranslatorForm;
use crate::wallet_task::{WalletCommand, WalletEvent, WalletState};
use ehash_cli::melt::MeltPreviewResponse;

/// Which tab is currently active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Wallet,
    Mint,
    Send,
    Receive,
    Cashout,
    Tranches,
    Translator,
    PairMobile,
    Settings,
}

/// Tracks which async operation is in-flight (for spinner overlay).
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum BusyState {
    Idle,
    Sending,
    Minting,
    Melting,
    Receiving,
    GeneratingWallet,
    ImportingWallet,
}

impl BusyState {
    fn label(&self) -> &str {
        match self {
            Self::Idle => "",
            Self::Sending => "Creating token...",
            Self::Minting => "Minting tokens...",
            Self::Melting => "Executing melt...",
            Self::Receiving => "Receiving token...",
            Self::GeneratingWallet => "Generating wallet...",
            Self::ImportingWallet => "Importing wallet...",
        }
    }
}

/// State for the melt confirmation modal.
#[derive(Debug, Clone, Default)]
pub struct ConfirmMeltState {
    pub open: bool,
    pub keyset_id: String,
    pub amount: u64,
    pub invoice: String,
    pub preview: Option<MeltPreviewResponse>,
}

/// Main application state.
pub struct ForgeApp {
    active_tab: ActiveTab,
    wallet_state: WalletState,
    translator_status: TranslatorStatus,
    translator_form: TranslatorForm,
    forge_view: ForgeView,
    previous_balance: Option<u64>,
    melt_form: MeltForm,
    send_form: SendForm,
    receive_form: ReceiveForm,
    onboarding_form: OnboardingForm,
    pair_form: PairForm,
    settings_form: SettingsForm,
    config: ForgeConfig,

    /// Whether the wallet key is loaded and ready.
    wallet_initialized: bool,
    /// The wallet's hpub (set after key is loaded).
    wallet_hpub: Option<String>,

    /// Async operation in-flight indicator.
    busy: BusyState,
    /// Last error from the wallet task, shown until dismissed.
    last_error: Option<String>,
    /// Melt confirmation modal state.
    confirm_melt: ConfirmMeltState,

    /// Receiver for wallet events from the background task.
    event_rx: mpsc::Receiver<WalletEvent>,
    /// Sender for commands to the wallet background task.
    wallet_cmd_tx: tokio_mpsc::UnboundedSender<WalletCommand>,

    /// Shared state from the pair service (Iroh endpoint for mobile pairing).
    pair_service: Option<std::sync::Arc<crate::pair_service::PairServiceState>>,

    /// Tokio runtime handle for the background task.
    _runtime: tokio::runtime::Runtime,
}

impl ForgeApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        ui::theme::install_theme(&cc.egui_ctx);

        let (event_tx, event_rx) = mpsc::channel();
        let (cmd_tx, cmd_rx) = tokio_mpsc::unbounded_channel();

        let ctx = cc.egui_ctx.clone();

        // Build tokio runtime for background tasks
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("Failed to create tokio runtime");

        // Load persisted config (falls back to defaults if missing)
        let config = ForgeConfig::load();
        let settings_form = SettingsForm::from_config(&config);

        // Select mint transport based on config (iroh default, or http).
        let transport: Box<dyn MintTransportClient> = if config.mint_transport == "http" {
            if config.mint_http_url.is_empty() {
                tracing::warn!("HTTP transport selected but mint_http_url is empty — wallet task will fail to connect");
            } else {
                tracing::info!(mint_http_url = %config.mint_http_url, "Using HTTP transport for mint");
            }
            Box::new(HttpMintTransport::new(
                config.mint_http_url.clone(),
                config.mint_node_id.clone(),
            ))
        } else if config.mint_node_id.is_empty() {
            tracing::warn!("No mint_node_id configured — wallet task will fail to connect");
            // Placeholder so the UI can still render the settings page.
            let placeholder = "0000000000000000000000000000000000000000000000000000000000000000";
            let endpoint_id = IrohMintTransport::parse_node_id(placeholder)
                .expect("placeholder node ID must parse");
            Box::new(IrohMintTransport::new(endpoint_id, String::new()))
        } else {
            match IrohMintTransport::parse_node_id(&config.mint_node_id) {
                Ok(endpoint_id) => {
                    let mut transport =
                        IrohMintTransport::new(endpoint_id, config.mint_node_id.clone());
                    if !config.mint_host.is_empty() {
                        if let Ok(addr) = config.mint_host.parse::<std::net::SocketAddr>() {
                            tracing::info!(mint_host = %addr, "Using direct address hint for mint");
                            transport = transport.with_direct_addr(addr);
                        } else {
                            tracing::warn!(mint_host = %config.mint_host, "Invalid mint_host address, ignoring");
                        }
                    }
                    Box::new(transport)
                }
                Err(e) => {
                    tracing::error!("Invalid mint_node_id in config: {}", e);
                    let placeholder =
                        "0000000000000000000000000000000000000000000000000000000000000000";
                    let endpoint_id = IrohMintTransport::parse_node_id(placeholder).unwrap();
                    Box::new(IrohMintTransport::new(endpoint_id, String::new()))
                }
            }
        };

        // Spawn wallet background task. It publishes the mint's keyset
        // units, which the pair service needs to harvest one unit at a time.
        let keyset_units = crate::wallet_task::KeysetUnits::default();
        let event_tx_clone = event_tx.clone();
        runtime.spawn(crate::wallet_task::wallet_task(
            transport,
            event_tx_clone,
            cmd_rx,
            ctx.clone(),
            keyset_units.clone(),
        ));

        // Spawn translator monitor task
        let event_tx_translator = event_tx;
        runtime.spawn(crate::translator::translator_monitor_task(
            event_tx_translator,
            ctx,
        ));

        // Start pair service (Iroh endpoint for mobile pairing)
        let pair_service = {
            let token_path = ehash_cli::wallet::wallet_path()
                .map(|wp| ehash_cli::mint::token_store_path(&wp))
                .unwrap_or_else(|_| std::path::PathBuf::from("/tmp/ehash-tokens.json"));
            match runtime.block_on(crate::pair_service::start_pair_service(
                &config.mint_node_id,
                &token_path,
                config.harvest_reserve,
                keyset_units,
            )) {
                Ok(state) => {
                    tracing::info!(node_id = %state.node_id, "Pair service started");
                    Some(state)
                }
                Err(e) => {
                    tracing::warn!("Failed to start pair service: {e}");
                    None
                }
            }
        };

        Self {
            active_tab: ActiveTab::Wallet,
            wallet_state: WalletState::default(),
            translator_status: TranslatorStatus::default(),
            translator_form: TranslatorForm::default(),
            forge_view: ForgeView::new(),
            previous_balance: None,
            melt_form: MeltForm::default(),
            send_form: SendForm::default(),
            receive_form: ReceiveForm::default(),
            onboarding_form: OnboardingForm::default(),
            pair_form: PairForm::default(),
            settings_form,
            config,
            wallet_initialized: false,
            wallet_hpub: None,
            busy: BusyState::Idle,
            last_error: None,
            confirm_melt: ConfirmMeltState::default(),
            event_rx,
            wallet_cmd_tx: cmd_tx,
            pair_service,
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
                    // Forward translator status to pair service for mobile queries
                    if let Some(ref ps) = self.pair_service {
                        let ps = Arc::clone(ps);
                        let s = status.clone();
                        // Fire-and-forget async update (non-blocking from UI thread)
                        std::thread::spawn(move || {
                            let rt = tokio::runtime::Builder::new_current_thread()
                                .enable_all()
                                .build()
                                .unwrap();
                            rt.block_on(ps.update_translator_status(s));
                        });
                    }
                    self.translator_status = status;
                }
                WalletEvent::Error(msg) => {
                    tracing::warn!("Wallet error: {}", msg);
                    self.busy = BusyState::Idle;
                    self.last_error = Some(msg.clone());
                    self.onboarding_form.error_message = Some(msg.clone());
                    if self.active_tab == ActiveTab::Receive {
                        self.receive_form.status =
                            Some(crate::ui::receive_view::ReceiveStatus::Error(msg));
                    }
                }
                WalletEvent::WalletLoaded { hpub } => {
                    self.busy = BusyState::Idle;
                    self.wallet_initialized = true;
                    self.wallet_hpub = Some(hpub);
                }
                WalletEvent::WalletGenerated { hpub, secret_hex } => {
                    self.busy = BusyState::Idle;
                    self.wallet_hpub = Some(hpub);
                    self.onboarding_form.generated_secret = Some(secret_hex);
                }
                WalletEvent::WalletMissing => {
                    self.busy = BusyState::Idle;
                    self.wallet_initialized = false;
                    self.wallet_hpub = None;
                    self.onboarding_form.corrupt = None;
                }
                WalletEvent::WalletCorrupt { path, error } => {
                    self.busy = BusyState::Idle;
                    self.wallet_initialized = false;
                    self.wallet_hpub = None;
                    self.onboarding_form.corrupt = Some((path, error));
                }
                WalletEvent::MintSuccess { amount, count } => {
                    self.busy = BusyState::Idle;
                    tracing::info!(amount, count, "Mint success");
                }
                WalletEvent::SendSuccess { token } => {
                    self.busy = BusyState::Idle;
                    self.send_form.last_token = Some(token);
                }
                WalletEvent::ReceiveSuccess { amount } => {
                    self.busy = BusyState::Idle;
                    self.receive_form.status =
                        Some(crate::ui::receive_view::ReceiveStatus::Success(amount));
                }
                WalletEvent::MeltSuccess => {
                    self.busy = BusyState::Idle;
                    self.confirm_melt = ConfirmMeltState::default();
                }
                WalletEvent::MeltPreviewResult { preview } => {
                    self.melt_form.preview = Some(preview.clone());
                    self.confirm_melt.preview = Some(preview);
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
                let tranche = match self
                    .wallet_state
                    .tranche_config
                    .as_ref()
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

                let melting_expiry_blocks = self
                    .wallet_state
                    .tranche_config
                    .as_ref()
                    .map(|tc| tc.melting_expiry_blocks)
                    .unwrap_or(2016);
                let max_lifetime_secs = melting_expiry_blocks * 600;
                let secs_until_expiry = match phase {
                    KeysetPhase::Expired => 0,
                    KeysetPhase::Melting => {
                        // Use real expiry data if available
                        match (kb.expires_at_height, self.wallet_state.current_height) {
                            (Some(expires), Some(current)) if current < expires => {
                                (expires - current) * 600
                            }
                            (Some(expires), Some(current)) if current >= expires => 0,
                            _ => max_lifetime_secs, // fallback if height unknown
                        }
                    }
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
    fn handle_forge_events(&mut self, events: Vec<ForgeEvent>) {
        for event in events {
            match event {
                ForgeEvent::MeltRequested {
                    keyset_id,
                    amount,
                    invoice,
                } => {
                    self.confirm_melt = ConfirmMeltState {
                        open: true,
                        keyset_id,
                        amount,
                        invoice,
                        preview: None,
                    };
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

        // If wallet is not initialized, show onboarding instead of normal UI
        if !self.wallet_initialized {
            let mut ready = false;
            egui::CentralPanel::default().show(ctx, |ui| {
                ready =
                    ui::onboarding_view::render(ui, &mut self.onboarding_form, &self.wallet_cmd_tx);
            });
            if ready {
                self.wallet_initialized = true;
            }
            return;
        }

        egui::TopBottomPanel::top("tab_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.active_tab, ActiveTab::Wallet, "Wallet");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Mint, "Mint");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Send, "Send");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Receive, "Receive");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Cashout, "Cashout");

                ui.separator();

                ui.selectable_value(&mut self.active_tab, ActiveTab::Tranches, "Tranches");
                ui.selectable_value(&mut self.active_tab, ActiveTab::Translator, "Translator");
                ui.selectable_value(&mut self.active_tab, ActiveTab::PairMobile, "Pair");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.selectable_value(&mut self.active_tab, ActiveTab::Settings, "\u{2699}");

                    // Connection status indicator
                    let (color, tooltip) = match self.wallet_state.connection_status {
                        crate::wallet_task::ConnectionStatus::Connected => {
                            (crate::ui::theme::SUCCESS, "Mint: connected")
                        }
                        crate::wallet_task::ConnectionStatus::Connecting => {
                            (crate::ui::theme::WARNING, "Mint: connecting...")
                        }
                        crate::wallet_task::ConnectionStatus::Disconnected => {
                            (crate::ui::theme::ERROR, "Mint: disconnected")
                        }
                    };
                    let dot = ui.colored_label(color, "\u{25CF}");
                    dot.on_hover_text(tooltip);
                });
            });
        });

        // Melting deadline alert banner — show when tokens are at risk of expiring
        self.render_melting_alerts(ctx);

        egui::CentralPanel::default().show(ctx, |ui| {
            // Show hpub header on wallet-related tabs
            if matches!(
                self.active_tab,
                ActiveTab::Wallet | ActiveTab::Mint | ActiveTab::Send | ActiveTab::Receive
            ) {
                if let Some(ref hpub) = self.wallet_hpub {
                    ui.horizontal(|ui| {
                        ui.weak("hpub:");
                        ui.monospace(hpub);
                        ui::theme::copy_button(ui, hpub);
                    });
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(8.0);
                }
            }

            // The balance cannot be trusted while the token store is unreadable.
            if let Some(ref err) = self.wallet_state.store_error {
                ui.colored_label(
                    ui::theme::ERROR,
                    format!("\u{26A0} Token store unreadable, balance unknown: {}", err),
                );
                ui.add_space(8.0);
            }

            // Errors from Send/Mint/Cashout operations
            if matches!(
                self.active_tab,
                ActiveTab::Mint | ActiveTab::Send | ActiveTab::Cashout
            ) {
                let mut dismiss = false;
                if let Some(ref err) = self.last_error {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(ui::theme::ERROR, err);
                        if ui.small_button("Dismiss").clicked() {
                            dismiss = true;
                        }
                    });
                    ui.add_space(8.0);
                }
                if dismiss {
                    self.last_error = None;
                }
            }

            match self.active_tab {
                ActiveTab::Wallet => {
                    let snapshot = self.build_snapshot();
                    let events = self.forge_view.show(ui, &snapshot);
                    self.handle_forge_events(events);
                }
                ActiveTab::Mint => {
                    if ui::mint_view::render(ui, &self.wallet_state, &self.wallet_cmd_tx) {
                        self.busy = BusyState::Minting;
                        self.last_error = None;
                    }
                }
                ActiveTab::Send => {
                    if ui::send_view::render(
                        ui,
                        &self.wallet_state,
                        &mut self.send_form,
                        &self.wallet_cmd_tx,
                    ) {
                        self.busy = BusyState::Sending;
                        self.last_error = None;
                    }
                }
                ActiveTab::Receive => {
                    if ui::receive_view::render(ui, &mut self.receive_form, &self.wallet_cmd_tx) {
                        self.busy = BusyState::Receiving;
                    }
                }
                ActiveTab::Cashout => {
                    ui::cashout_view::render(
                        ui,
                        &self.wallet_state,
                        &mut self.melt_form,
                        &self.wallet_cmd_tx,
                        &mut self.confirm_melt,
                    );
                }
                ActiveTab::Tranches => {
                    ui::tranches_view::render(ui, &self.wallet_state);
                }
                ActiveTab::Translator => {
                    ui::translator_view::render(
                        ui,
                        &self.translator_status,
                        self.wallet_hpub.as_deref(),
                        &mut self.translator_form,
                    );
                }
                ActiveTab::PairMobile => {
                    ui::pair_view::render(
                        ui,
                        &mut self.pair_form,
                        &self.config.mint_node_id,
                        self.pair_service.as_ref(),
                    );
                }
                ActiveTab::Settings => {
                    ui::settings_view::render(
                        ui,
                        &mut self.settings_form,
                        self.wallet_hpub.as_deref(),
                    );
                }
            }
        });

        // Melt confirmation modal
        if self.confirm_melt.open {
            self.render_confirm_melt_modal(ctx);
        }

        // Busy spinner overlay
        if self.busy != BusyState::Idle {
            let screen = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("busy_overlay"),
            ));
            painter.rect_filled(screen, 0.0, egui::Color32::from_black_alpha(120));

            egui::Area::new(egui::Id::new("busy_spinner"))
                .fixed_pos(screen.center() - egui::Vec2::new(60.0, 20.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(self.busy.label());
                    });
                });
        }
    }
}

impl ForgeApp {
    /// Render melting deadline alert banner when tokens are at risk of expiring.
    fn render_melting_alerts(&mut self, ctx: &egui::Context) {
        // Only show the banner if we have timing data
        let current_height = match self.wallet_state.current_height {
            Some(h) => h,
            None => return,
        };

        // Build alert data (owned, no borrows from self)
        let mut alerts: Vec<(String, u64, u64)> = self
            .wallet_state
            .keysets
            .iter()
            .filter(|kb| {
                kb.lifecycle == crate::wallet_task::KeysetLifecycle::Melting && kb.balance > 0
            })
            .filter_map(|kb| {
                kb.expires_at_height.map(|expires| {
                    let remaining_secs = if current_height < expires {
                        (expires - current_height) * 600
                    } else {
                        0
                    };
                    (kb.keyset_id.clone(), kb.balance, remaining_secs)
                })
            })
            .collect();

        if alerts.is_empty() {
            return;
        }

        // Sort by urgency (least time remaining first)
        alerts.sort_by_key(|(_, _, secs)| *secs);

        let mut navigate_to_cashout = false;

        egui::TopBottomPanel::top("melting_alert_banner").show(ctx, |ui| {
            for (keyset_id, balance, remaining_secs) in &alerts {
                let hours_remaining = *remaining_secs / 3600;
                let days_remaining = hours_remaining / 24;

                // Escalate color: yellow/orange when >48h, red when <48h
                let alert_color = if hours_remaining < 48 {
                    ui::theme::ERROR
                } else {
                    ui::theme::WARNING
                };

                let time_str = if days_remaining > 0 {
                    format!(
                        "{} day{}",
                        days_remaining,
                        if days_remaining == 1 { "" } else { "s" }
                    )
                } else if hours_remaining > 0 {
                    format!(
                        "{} hour{}",
                        hours_remaining,
                        if hours_remaining == 1 { "" } else { "s" }
                    )
                } else {
                    let minutes = *remaining_secs / 60;
                    format!("{} min", minutes)
                };

                let keyset_short = if keyset_id.len() > 8 {
                    format!("{}...", &keyset_id[..8])
                } else {
                    keyset_id.clone()
                };

                ui.horizontal(|ui| {
                    ui.colored_label(alert_color, "\u{26A0}"); // warning sign
                    ui.colored_label(
                        alert_color,
                        format!(
                            "You have {} ehash expiring in {}. Melt now to avoid loss.",
                            balance, time_str
                        ),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Cashout").clicked() {
                            navigate_to_cashout = true;
                        }
                        ui.weak(format!("[{}]", keyset_short));
                    });
                });
            }
        });

        if navigate_to_cashout {
            self.active_tab = ActiveTab::Cashout;
        }
    }

    fn render_confirm_melt_modal(&mut self, ctx: &egui::Context) {
        egui::Window::new("Confirm Melt")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("You are about to melt tokens to Lightning:");
                ui.add_space(8.0);

                egui::Grid::new("confirm_melt_details")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("Keyset:");
                        ui.monospace(&self.confirm_melt.keyset_id);
                        ui.end_row();
                        ui.strong("Amount:");
                        ui.label(format!("{} ehash", self.confirm_melt.amount));
                        ui.end_row();
                        ui.strong("Invoice:");
                        let inv = &self.confirm_melt.invoice;
                        let display = if inv.len() > 40 {
                            format!("{}...{}", &inv[..20], &inv[inv.len() - 12..])
                        } else {
                            inv.clone()
                        };
                        ui.monospace(display);
                        ui.end_row();
                    });

                if let Some(ref preview) = self.confirm_melt.preview {
                    ui.add_space(8.0);
                    ui.colored_label(
                        ui::theme::SUCCESS,
                        format!(
                            "You will receive ~{} sats ({:.4} sat/ehash)",
                            preview.sat_amount, preview.ehash_to_sat_ratio
                        ),
                    );
                }

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Confirm").clicked() {
                        self.busy = BusyState::Melting;
                        self.last_error = None;
                        let _ = self.wallet_cmd_tx.send(WalletCommand::ExecuteMelt {
                            keyset_id: self.confirm_melt.keyset_id.clone(),
                            amount: self.confirm_melt.amount,
                            invoice: self.confirm_melt.invoice.clone(),
                        });
                        self.confirm_melt.open = false;
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_melt = ConfirmMeltState::default();
                    }
                });
            });
    }
}

fn tier_from_index(index: usize) -> Tier {
    match index {
        0 => Tier::Iron,
        1 => Tier::Bronze,
        2 => Tier::Silver,
        3 => Tier::Gold,
        4 => Tier::Platinum,
        5 => Tier::Ruby,
        _ => Tier::Firstfruit,
    }
}
