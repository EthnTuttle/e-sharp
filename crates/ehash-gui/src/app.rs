use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::info;

use crate::channels::{Command, Event, WalletState};
use crate::persistence::config::AppConfig;
use crate::persistence::watcher::config_watcher_task;
use crate::persistence::Persistence;
use crate::supervisor::monitor::ProcessStats;
use crate::supervisor::supervisor_task;
use crate::types::{ServiceId, ServiceState};
use crate::ui::alerts::{Alert, AlertLevel, AlertRing};
use crate::ui::log_viewer::LogBuffer;
use crate::wallet::balance::empty_wallet;
use crate::wallet::melt::MeltForm;
use crate::wallet::task::{wallet_task, WalletCommand};
use crate::wallet::tranche::TrancheState;
use crate::forge::ForgeState;

#[derive(Debug, Clone, PartialEq)]
pub enum ActiveView {
    Stack,
    Mining,
    Forge,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ForgeSubTab {
    Ingots,
    Compact,
    Cashout,
    Tranches,
    Node,
}

pub struct EhashGui {
    pub active_view: ActiveView,
    pub forge_sub_tab: ForgeSubTab,
    pub selected_service: Option<ServiceId>,
    pub config: AppConfig,
    pub show_config: bool,
    pub service_states: HashMap<ServiceId, ServiceState>,
    pub resource_stats: HashMap<ServiceId, ProcessStats>,
    pub log_buffer: LogBuffer,
    pub wallet_state: WalletState,
    pub melt_form: MeltForm,
    pub tranche_state: TrancheState,
    pub forge_state: ForgeState,
    pub sync_status: Option<(f64, u64, u64)>,
    pub restart_required: Option<(ServiceId, String)>,
    pub last_error: Option<String>,
    pub ln_operation_result: Option<(bool, String)>,
    pub funding_address: Option<String>,
    pub persistence: std::sync::Arc<Persistence>,
    pub service_started_at: HashMap<ServiceId, Instant>,
    pub alerts: AlertRing,

    event_rx: Receiver<Event>,
    cmd_tx: tokio_mpsc::UnboundedSender<Command>,
    wallet_cmd_tx: tokio_mpsc::UnboundedSender<WalletCommand>,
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

        let config = persistence.load_config().unwrap_or_default();
        let persistence = std::sync::Arc::new(persistence);

        let (event_tx, event_rx) = mpsc::channel::<Event>();

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("Failed to create tokio runtime");

        let ctx = cc.egui_ctx.clone();

        // Spawn the single supervisor task.
        let (cmd_tx, cmd_rx) = tokio_mpsc::unbounded_channel::<Command>();
        let sup_config = config.clone();
        let sup_event_tx = event_tx.clone();
        let sup_ctx = ctx.clone();
        runtime.spawn(supervisor_task(sup_config, sup_event_tx, cmd_rx, sup_ctx));

        // Spawn wallet background task.
        let (wallet_cmd_tx, wallet_cmd_rx) = tokio_mpsc::unbounded_channel::<WalletCommand>();
        let mint_url = config
            .mint_url
            .clone()
            .unwrap_or_else(|| "http://127.0.0.1:3339".to_string());
        let wallet_event_tx = event_tx.clone();
        let wallet_ctx = ctx.clone();
        runtime.spawn(wallet_task(mint_url, wallet_event_tx, wallet_cmd_rx, wallet_ctx));

        // Spawn config file watcher task.
        let watcher_event_tx = event_tx.clone();
        let watcher_ctx = ctx.clone();
        let config_path = persistence.config_path();
        runtime.spawn(config_watcher_task(config_path, watcher_event_tx, watcher_ctx));

        Self {
            active_view: ActiveView::Stack,
            forge_sub_tab: ForgeSubTab::Ingots,
            selected_service: Some(ServiceId::Bitcoind),
            config,
            show_config: false,
            service_states: HashMap::new(),
            resource_stats: HashMap::new(),
            log_buffer: LogBuffer::new(1000),
            wallet_state: empty_wallet(),
            melt_form: MeltForm::default(),
            tranche_state: TrancheState::default(),
            forge_state: ForgeState::new(),
            sync_status: None,
            restart_required: None,
            last_error: None,
            ln_operation_result: None,
            funding_address: None,
            persistence,
            service_started_at: HashMap::new(),
            alerts: AlertRing::new(),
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
                                service,
                                level: AlertLevel::Critical,
                                message: format!("{} crashed: {}", service.display_name(), reason),
                            });
                        }
                        ServiceState::Running => {
                            if let Some(ServiceState::Failed(_)) = prev_state {
                                self.alerts.push(Alert {
                                    timestamp: Instant::now(),
                                    service,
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
                Event::WalletUpdate(state) => {
                    self.wallet_state = state;
                }
                Event::Error { msg } => {
                    self.last_error = Some(msg);
                }
                Event::ResourceUpdate { service, stats } => {
                    self.resource_stats.insert(service, stats);
                }
                Event::ConfigReloaded(new_config) => {
                    self.config = new_config;
                }
                Event::SyncProgress {
                    progress,
                    blocks,
                    headers,
                    synced: _,
                } => {
                    self.sync_status = Some((progress, blocks, headers));
                }
                Event::RestartRequired { service, reason } => {
                    self.alerts.push(Alert {
                        timestamp: Instant::now(),
                        service,
                        level: AlertLevel::Warning,
                        message: format!("{} requires restart", service.display_name()),
                    });
                    self.restart_required = Some((service, reason));
                }
                Event::LnOperationResult { success, message } => {
                    self.ln_operation_result = Some((success, message));
                }
                Event::FundingAddress(address) => {
                    self.funding_address = Some(address);
                }
            }
        }
    }
}

impl eframe::App for EhashGui {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();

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
            ActiveView::Mining => {}
            ActiveView::Forge => {}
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
