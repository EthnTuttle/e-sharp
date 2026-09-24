use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::info;

use crate::channels::{Command, Event, LightningViewState, WalletState};
use crate::persistence::config::AppConfig;
use crate::persistence::watcher::config_watcher_task;
use crate::persistence::Persistence;
use crate::supervisor::metrics_poller::StructuredMetricsMap;
use crate::supervisor::monitor::ProcessStats;
use crate::supervisor::supervisor_task;
use crate::types::{ServiceId, ServiceState};
use crate::ui::alerts::{Alert, AlertLevel, AlertRing};
use crate::ui::connections::ConnectionsState;
use crate::ui::log_viewer::LogBuffer;
use crate::ui::setup_wizard::SetupWizard;
use crate::wallet::balance::empty_wallet;
use crate::wallet::task::{wallet_task, WalletCommand};

/// A pending confirmation dialog before executing a destructive command.
#[derive(Debug, Clone)]
pub struct ConfirmDialog {
    pub title: String,
    pub message: String,
    pub command: Command,
}

/// Form state for LN channel management in the Stack view.
#[derive(Debug, Clone, Default)]
pub struct LnManagementForm {
    pub connect_node_id: String,
    pub connect_address: String,
    pub open_node_id: String,
    pub open_address: String,
    pub open_amount_sats: String,
    pub open_push_msat: String,
    /// On-chain send form fields — kept SEPARATE from the channel-open/connect
    /// fields so a stale channel-size amount or peer address can never leak into
    /// an irreversible on-chain send.
    pub onchain_send_address: String,
    pub onchain_send_amount_sats: String,
    /// A parsed, validated on-chain send awaiting explicit confirmation.
    pub pending_onchain_send: Option<PendingOnchainSend>,
    pub funding_address: Option<String>,
    pub action_status: Option<String>,
    pub action_is_error: bool,
    /// When action_status was last set. Feedback is shown for a bounded window
    /// (see ACTION_STATUS_TTL) then expires, so the routine 5s poll no longer
    /// wipes it instantly yet it does not linger forever either.
    pub action_status_at: Option<Instant>,
}

/// How long an LN action status message stays visible before expiring.
pub const ACTION_STATUS_TTL: Duration = Duration::from_secs(30);

impl LnManagementForm {
    /// Set the action status feedback with the current timestamp.
    pub fn set_action_status(&mut self, msg: String, is_error: bool) {
        self.action_status = Some(msg);
        self.action_is_error = is_error;
        self.action_status_at = Some(Instant::now());
    }

    /// The action status message if it is still within its TTL, else None.
    pub fn fresh_action_status(&self) -> Option<(&str, bool)> {
        match (&self.action_status, self.action_status_at) {
            (Some(msg), Some(ts)) if ts.elapsed() <= ACTION_STATUS_TTL => {
                Some((msg.as_str(), self.action_is_error))
            }
            _ => None,
        }
    }
}

/// A validated on-chain send held pending a confirmation click.
#[derive(Debug, Clone)]
pub struct PendingOnchainSend {
    pub address: String,
    pub amount_sats: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActiveView {
    Stack,
    Lightning,
    Connections,
}

/// Status message from a DB reset operation.
#[derive(Debug, Clone)]
pub struct DbResetStatus {
    pub success: bool,
    pub message: String,
}

pub struct EhashGui {
    pub active_view: ActiveView,
    pub selected_service: Option<ServiceId>,
    pub config: AppConfig,
    pub show_config: bool,
    pub service_states: HashMap<ServiceId, ServiceState>,
    pub resource_stats: HashMap<ServiceId, ProcessStats>,
    pub structured_metrics: StructuredMetricsMap,
    pub log_buffer: LogBuffer,
    pub wallet_state: WalletState,
    pub restart_required: Option<(ServiceId, String)>,
    /// Most recent transient error + when it arrived. Expires like an alert so a
    /// single stale error can never permanently mask the alert ring.
    pub last_error: Option<(String, Instant)>,
    pub persistence: std::sync::Arc<Persistence>,
    pub service_started_at: HashMap<ServiceId, Instant>,
    pub alerts: AlertRing,
    pub setup_wizard: Option<SetupWizard>,
    pub confirm_dialog: Option<ConfirmDialog>,
    pub db_reset_status: Option<DbResetStatus>,
    pub ln_form: LnManagementForm,
    pub ln_view: LightningViewState,
    pub boltz_view: crate::channels::BoltzViewState,
    pub connections_state: ConnectionsState,
    /// Remote host reachability: `None` until the first health report.
    pub remote_host_reachable: Option<bool>,
    /// Cached remote host label for the UI (from config / health events).
    pub remote_host_name: Option<String>,

    event_rx: Receiver<Event>,
    cmd_tx: tokio_mpsc::UnboundedSender<Command>,
    pub(crate) wallet_cmd_tx: tokio_mpsc::UnboundedSender<WalletCommand>,
    _runtime: tokio::runtime::Runtime,
}

impl EhashGui {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let persistence = match Persistence::new() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Failed to initialize persistence: {}", e);
                std::process::exit(1);
            }
        };

        // Distinguish a missing config (fine — first run) from a malformed one.
        // A parse error must NOT silently reset to defaults (which would flip a
        // remote deployment to all-local management with no explanation); surface
        // it as a sticky error and start from defaults without clobbering the file.
        let (config, config_load_error) = match persistence.load_config() {
            Ok(cfg) => (cfg, None),
            Err(e) => {
                let msg = format!(
                    "config.json could not be parsed ({e}); starting with defaults. \
                     Fix the file and restart — settings were NOT overwritten."
                );
                eprintln!("{msg}");
                (AppConfig::default(), Some(msg))
            }
        };
        let remote_host_name = config.remote_host.clone();
        let persistence = std::sync::Arc::new(persistence);

        let (event_tx, event_rx) = mpsc::channel::<Event>();

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("Failed to create tokio runtime");

        let ctx = cc.egui_ctx.clone();

        // Effective data-plane endpoints: supervisor writes, poller + wallet read.
        let (ep_tx, ep_rx) =
            tokio::sync::watch::channel(crate::supervisor::endpoints::Endpoints::default());

        // Spawn the single supervisor task.
        let (cmd_tx, cmd_rx) = tokio_mpsc::unbounded_channel::<Command>();
        let sup_config = config.clone();
        let sup_event_tx = event_tx.clone();
        let sup_ctx = ctx.clone();
        runtime.spawn(supervisor_task(
            sup_config,
            sup_event_tx,
            cmd_rx,
            sup_ctx,
            ep_tx,
        ));

        // Spawn wallet background task. It reads its mint/LDK endpoints from the
        // shared endpoints watch channel (no hardcoded localhost fallback).
        let (wallet_cmd_tx, wallet_cmd_rx) = tokio_mpsc::unbounded_channel::<WalletCommand>();
        let wallet_event_tx = event_tx.clone();
        let wallet_ctx = ctx.clone();
        runtime.spawn(wallet_task(
            ep_rx,
            wallet_event_tx,
            wallet_cmd_rx,
            wallet_ctx,
        ));

        // Spawn config file watcher task.
        let watcher_event_tx = event_tx.clone();
        let watcher_ctx = ctx.clone();
        let config_path = persistence.config_path();
        runtime.spawn(config_watcher_task(
            config_path,
            watcher_event_tx,
            watcher_ctx,
        ));

        // Trigger setup detection on startup.
        let _ = cmd_tx.send(Command::RunSetupDetection);

        Self {
            active_view: ActiveView::Stack,
            selected_service: Some(ServiceId::Bitcoind),
            config,
            show_config: false,
            service_states: HashMap::new(),
            resource_stats: HashMap::new(),
            structured_metrics: HashMap::new(),
            log_buffer: LogBuffer::new(1000),
            wallet_state: empty_wallet(),
            restart_required: None,
            last_error: config_load_error.map(|m| (m, Instant::now())),
            persistence,
            service_started_at: HashMap::new(),
            alerts: AlertRing::new(),
            setup_wizard: None,
            confirm_dialog: None,
            db_reset_status: None,
            ln_form: LnManagementForm::default(),
            ln_view: LightningViewState::default(),
            boltz_view: crate::channels::BoltzViewState::default(),
            connections_state: ConnectionsState::default(),
            remote_host_reachable: None,
            remote_host_name,
            event_rx,
            cmd_tx,
            wallet_cmd_tx,
            _runtime: runtime,
        }
    }

    pub fn send_command(&self, cmd: Command) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn send_wallet_command(&self, cmd: WalletCommand) {
        let _ = self.wallet_cmd_tx.send(cmd);
    }

    fn drain_events(&mut self) {
        while let Ok(event) = self.event_rx.try_recv() {
            match event {
                Event::ServiceStateChanged { service, state } => {
                    let prev_state = self.service_states.get(&service).cloned();

                    // Uptime tracking
                    match &state {
                        ServiceState::Running => {
                            self.service_started_at
                                .entry(service)
                                .or_insert_with(Instant::now);
                        }
                        _ => {
                            self.service_started_at.remove(&service);
                        }
                    }

                    // Alert generation
                    match &state {
                        ServiceState::Failed(reason) => {
                            self.alerts.push(Alert {
                                timestamp: Instant::now(),
                                level: AlertLevel::Critical,
                                message: format!("{} crashed: {}", service.display_name(), reason),
                            });
                        }
                        ServiceState::Running => {
                            if let Some(ServiceState::Failed(_)) = prev_state {
                                self.alerts.push(Alert {
                                    timestamp: Instant::now(),
                                    level: AlertLevel::Info,
                                    message: format!("{} recovered", service.display_name()),
                                });
                            }
                        }
                        _ => {}
                    }

                    self.service_states.insert(service, state);
                }
                Event::LogLine { service, line } => {
                    self.log_buffer.push(service, line);
                }
                Event::WalletUpdate(mut state) => {
                    // Only touch action feedback when this update actually carries a
                    // result. Routine 5s polls always have ldk_action_result: None —
                    // clearing here would wipe success/error messages (including an
                    // irreversible on-chain send's txid) within one poll tick. Instead
                    // feedback expires on its own TTL (fresh_action_status).
                    if let Some(result) = state.ldk_action_result.take() {
                        match &result {
                            crate::channels::LdkActionResult::Success(msg) => {
                                self.ln_form.set_action_status(msg.clone(), false);
                                // Persist bech32 funding addresses (mainnet bc1,
                                // testnet/signet tb1, regtest bcrt1) for the copyable
                                // display. bcrt1 does NOT start with "bc1".
                                if msg.starts_with("bc1")
                                    || msg.starts_with("tb1")
                                    || msg.starts_with("bcrt1")
                                {
                                    self.ln_form.funding_address = Some(msg.clone());
                                }
                            }
                            crate::channels::LdkActionResult::Error(msg) => {
                                self.ln_form.set_action_status(msg.clone(), true);
                            }
                        }
                    }
                    self.wallet_state = state;
                }
                Event::Error { msg } => {
                    self.last_error = Some((msg, Instant::now()));
                }
                Event::ResourceUpdate { service, stats } => {
                    self.resource_stats.insert(service, stats);
                }
                Event::ConfigReloaded(new_config) => {
                    self.remote_host_name = new_config.remote_host.clone();
                    // Forward to the supervisor so it re-derives topology (the
                    // supervisor holds its own cloned config).
                    let _ = self.cmd_tx.send(Command::ConfigChanged(new_config.clone()));
                    self.config = new_config;
                }
                Event::RemoteHostHealth { host, reachable } => {
                    let was = self.remote_host_reachable;
                    self.remote_host_name = Some(host.clone());
                    self.remote_host_reachable = Some(reachable);
                    // Drop stale structured metrics for remote services the moment
                    // the host goes down, so the HUD blanks immediately instead of
                    // showing the last-good snapshot until the next poll (~7s).
                    if !reachable {
                        self.structured_metrics
                            .retain(|&svc, _| !self.config.is_remote(svc));
                    }
                    if was != Some(false) && !reachable {
                        self.alerts.push(Alert {
                            timestamp: Instant::now(),
                            level: AlertLevel::Critical,
                            message: format!("Remote host {host} unreachable"),
                        });
                    } else if was == Some(false) && reachable {
                        self.alerts.push(Alert {
                            timestamp: Instant::now(),
                            level: AlertLevel::Info,
                            message: format!("Remote host {host} back online"),
                        });
                    }
                }
                Event::StructuredMetrics(metrics_map) => {
                    for (service, metrics) in metrics_map {
                        self.structured_metrics.insert(service, metrics);
                    }
                }
                Event::SetupDetection { .. } => {
                    // Legacy detection event — superseded by SetupNeeded.
                }
                Event::SetupNeeded(needed) => {
                    if needed && self.setup_wizard.is_none() {
                        // Initialize wizard with default unit states (will be detected).
                        self.setup_wizard = Some(SetupWizard::new(
                            crate::supervisor::systemd::UnitFileState::NotFound,
                            crate::supervisor::systemd::UnitFileState::NotFound,
                        ));
                    }
                }
                Event::BinaryDiscovered { name, info } => {
                    if let Some(wizard) = &mut self.setup_wizard {
                        match name.as_str() {
                            "ehash-mint" => {
                                wizard.mint_binary = match info {
                                    Some(i) => crate::ui::setup_wizard::AsyncStatus::Success(i),
                                    None => crate::ui::setup_wizard::AsyncStatus::Failed(
                                        "Not found in any known location".into(),
                                    ),
                                };
                            }
                            "ehash-jdc" => {
                                wizard.jdc_binary = match info {
                                    Some(i) => crate::ui::setup_wizard::AsyncStatus::Success(i),
                                    None => crate::ui::setup_wizard::AsyncStatus::Failed(
                                        "Not found in any known location".into(),
                                    ),
                                };
                            }
                            "ehash-translator" => {
                                wizard.translator_binary = match info {
                                    Some(i) => crate::ui::setup_wizard::AsyncStatus::Success(i),
                                    None => crate::ui::setup_wizard::AsyncStatus::Failed(
                                        "Not found in any known location".into(),
                                    ),
                                };
                            }
                            "iroh-tunnel" => {
                                wizard.tunnel_binary = match info {
                                    Some(i) => crate::ui::setup_wizard::AsyncStatus::Success(i),
                                    None => crate::ui::setup_wizard::AsyncStatus::Failed(
                                        "Not found in any known location".into(),
                                    ),
                                };
                            }
                            _ => {}
                        }
                    }
                }
                Event::CookiePathDetected(path) => {
                    if let Some(wizard) = &mut self.setup_wizard {
                        if let Some(p) = path {
                            wizard.bitcoind_cookie_path = p.display().to_string();
                        }
                    }
                }
                Event::BitcoindRpcResult(result) => {
                    if let Some(wizard) = &mut self.setup_wizard {
                        wizard.bitcoind_status = match result {
                            Ok(status) => crate::ui::setup_wizard::AsyncStatus::Success(status),
                            Err(e) => crate::ui::setup_wizard::AsyncStatus::Failed(e),
                        };
                    }
                }
                Event::IrohConnectionResult(result) => {
                    if let Some(wizard) = &mut self.setup_wizard {
                        wizard.remote_connection_status = match result {
                            Ok(()) => crate::ui::setup_wizard::AsyncStatus::Success(()),
                            Err(e) => crate::ui::setup_wizard::AsyncStatus::Failed(e),
                        };
                    }
                }
                Event::TpConnectionResult(result) => {
                    if let Some(wizard) = &mut self.setup_wizard {
                        wizard.tp_connection_status = match result {
                            Ok(()) => crate::ui::setup_wizard::AsyncStatus::Success(()),
                            Err(e) => crate::ui::setup_wizard::AsyncStatus::Failed(e),
                        };
                    }
                }
                Event::BitcoinIpcCheckResult(diagnosis) => {
                    if let Some(wizard) = &mut self.setup_wizard {
                        wizard.ipc_diagnosis = Some(diagnosis);
                    }
                }
                Event::BitcoinIpcEnableResult(result) => {
                    if let Some(wizard) = &mut self.setup_wizard {
                        wizard.ipc_enable_status = match result {
                            Ok(()) => crate::ui::setup_wizard::AsyncStatus::Success(()),
                            Err(e) => crate::ui::setup_wizard::AsyncStatus::Failed(e),
                        };
                    }
                }
                Event::UnitWriteResult(result) => {
                    if let Some(wizard) = &mut self.setup_wizard {
                        if let Err(e) = result {
                            // Mark all launch items as failed
                            for (_name, status) in &mut wizard.launch_status {
                                *status = crate::ui::setup_wizard::AsyncStatus::Failed(format!(
                                    "Unit write failed: {}",
                                    e
                                ));
                            }
                        }
                    }
                }
                Event::ServiceLaunchProgress { service, success } => {
                    if let Some(wizard) = &mut self.setup_wizard {
                        for (name, status) in &mut wizard.launch_status {
                            if *name == service {
                                *status = if success {
                                    crate::ui::setup_wizard::AsyncStatus::Success(())
                                } else {
                                    crate::ui::setup_wizard::AsyncStatus::Failed(
                                        "Failed to start".into(),
                                    )
                                };
                            }
                        }
                    }
                }
                Event::SetupComplete => {
                    // The wizard will dismiss itself via the Complete action.
                }
                Event::PaymentsUpdate(mut state) => {
                    // A FetchPayments response never carries a summary (it is
                    // fetched separately). Preserve the previously-loaded summary
                    // so paginating or changing the filter does not wipe the
                    // summary card until its own FetchPaymentsSummary returns.
                    if state.summary.is_none() {
                        state.summary = self.ln_view.payments_state.summary.take();
                    }
                    self.ln_view.payments_state = state;
                }
                Event::PaymentsSummaryUpdate(summary) => {
                    self.ln_view.payments_state.summary = summary;
                }
                Event::LnurlUpdate(state) => {
                    self.ln_view.lnurl_state = state;
                }
                Event::LnurlInvoicesUpdate(invoices) => {
                    self.ln_view.lnurl_state.invoices = invoices;
                }
                Event::PeersUpdate(peers) => {
                    self.ln_view.peers = peers;
                }
                Event::BoltzInfoUpdate(info) => {
                    self.boltz_view.info = Some(info);
                }
                Event::BoltzSwapsUpdate { active, history } => {
                    self.boltz_view.active_swaps = active;
                    self.boltz_view.history = history;
                    self.boltz_view.loading = false;
                }
                Event::BoltzSwapCreated(_swap_id) => {
                    self.boltz_view.loading = false;
                    self.boltz_view.show_reverse_form = false;
                    self.boltz_view.show_submarine_form = false;
                    self.boltz_view.error = None;
                    let _ = self.wallet_cmd_tx.send(WalletCommand::BoltzListSwaps);
                }
                Event::BoltzError(msg) => {
                    self.boltz_view.loading = false;
                    self.boltz_view.error = Some(msg);
                }
                Event::DbResetResult { success, message } => {
                    self.db_reset_status = Some(DbResetStatus { success, message });
                }
            }
        }
    }
}

impl eframe::App for EhashGui {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();

        if let Some(wizard) = &mut self.setup_wizard {
            egui::CentralPanel::default().show(ctx, |ui| {
                wizard.render(ui);
            });
            // Drain wizard actions and dispatch as commands
            let actions: Vec<_> = wizard.actions.drain(..).collect();
            for action in actions {
                match action {
                    crate::ui::setup_wizard::WizardAction::DiscoverBinaries(names) => {
                        self.send_command(Command::DiscoverBinaries { names });
                    }
                    crate::ui::setup_wizard::WizardAction::DetectCookiePath => {
                        self.send_command(Command::DetectCookiePath);
                    }
                    crate::ui::setup_wizard::WizardAction::TestBitcoindRpc { url, cookie_path } => {
                        self.send_command(Command::TestBitcoindRpc { url, cookie_path });
                    }
                    crate::ui::setup_wizard::WizardAction::TestIrohConnection {
                        node_id,
                        relay_url,
                    } => {
                        self.send_command(Command::TestIrohConnection { node_id, relay_url });
                    }
                    crate::ui::setup_wizard::WizardAction::TestTpConnection { address } => {
                        self.send_command(Command::TestTpConnection { address });
                    }
                    crate::ui::setup_wizard::WizardAction::TestTpIpc { network, data_dir } => {
                        self.send_command(Command::TestTpIpc { network, data_dir });
                    }
                    crate::ui::setup_wizard::WizardAction::CheckBitcoinIpc {
                        network,
                        data_dir,
                    } => {
                        self.send_command(Command::CheckBitcoinIpc { network, data_dir });
                    }
                    crate::ui::setup_wizard::WizardAction::EnableBitcoinIpc {
                        service_path,
                        bitcoin_node_bin,
                    } => {
                        self.send_command(Command::EnableBitcoinIpc {
                            service_path,
                            bitcoin_node_bin,
                        });
                    }
                    crate::ui::setup_wizard::WizardAction::RestartBitcoinNode => {
                        self.send_command(Command::RestartBitcoinNode);
                    }
                    crate::ui::setup_wizard::WizardAction::WriteAndLaunch {
                        role,
                        operator_config,
                        jdc_config,
                        translator_config,
                        translator_binary,
                        tunnel_binary,
                        remote_node_id,
                    } => {
                        self.send_command(Command::WriteUnitsAndLaunch {
                            role,
                            operator_config,
                            jdc_config,
                            translator_config,
                            translator_binary,
                            tunnel_binary,
                            remote_node_id,
                        });
                    }
                    crate::ui::setup_wizard::WizardAction::Complete => {
                        self.setup_wizard = None;
                        return;
                    }
                }
            }
            return;
        }

        // Render confirmation dialog as a modal window if active.
        if let Some(dialog) = self.confirm_dialog.clone() {
            let mut dismissed = false;
            egui::Window::new(&dialog.title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(&dialog.message)
                            .color(egui::Color32::from_rgb(255, 180, 100)),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.button(egui::RichText::new("Cancel").strong()).clicked() {
                            dismissed = true;
                        }
                        ui.add_space(20.0);
                        let confirm_btn = ui.button(
                            egui::RichText::new("Yes, Delete Permanently")
                                .color(egui::Color32::from_rgb(255, 80, 80)),
                        );
                        if confirm_btn.clicked() {
                            self.send_command(dialog.command.clone());
                            dismissed = true;
                        }
                    });
                });
            if dismissed {
                self.confirm_dialog = None;
            }
        }

        self.render_top_panel(ctx);
        self.render_bottom_panel(ctx);

        if self.show_config {
            egui::SidePanel::right("config_panel")
                .min_width(280.0)
                .default_width(320.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        self.render_config_panel(ui);
                    });
                });
        }

        match self.active_view {
            ActiveView::Stack => {
                self.render_left_panel(ctx);
            }
            ActiveView::Lightning | ActiveView::Connections => {}
        }

        self.render_central_panel(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        info!("GUI shutting down — daemons continue running under systemd");
        self.send_command(Command::SaveShutdownState);
        // Brief pause to let the supervisor process the save command.
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
