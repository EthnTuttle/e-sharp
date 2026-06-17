use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::info;

use crate::channels::{RemoteMetrics, SlotCommand, SlotEvent, WalletState};
use crate::persistence::config::GuiConfig;
use crate::persistence::recovery::recover_state;
use crate::persistence::watcher::config_watcher_task;
use crate::persistence::Persistence;
use crate::supervisor::monitor::ProcessStats;
use crate::supervisor::supervisor_task;
use crate::types::{ServiceId, ServiceState, SlotId};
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
    pub active_slot: SlotId,
    pub num_slots: usize,
    pub port_base: u16,
    pub selected_service: Option<ServiceId>,
    pub config: GuiConfig,
    pub show_slot_config: bool,
    pub service_states: HashMap<(SlotId, ServiceId), ServiceState>,
    pub resource_stats: HashMap<(SlotId, ServiceId), ProcessStats>,
    pub log_buffer: LogBuffer,
    pub wallet_state: WalletState,
    pub melt_form: MeltForm,
    pub tranche_state: TrancheState,
    pub forge_state: ForgeState,
    pub sync_status: Option<(f64, u64, u64)>,
    pub restart_required: Option<(SlotId, ServiceId, String)>,
    pub last_error: Option<String>,
    pub ln_operation_result: Option<(bool, String)>,
    pub funding_address: Option<String>,
    pub remote_metrics: RemoteMetrics,
    pub iroh_local_node_id: Option<String>,
    pub persistence: std::sync::Arc<Persistence>,
    pub service_started_at: HashMap<(SlotId, ServiceId), Instant>,
    pub alerts: AlertRing,

    event_rx: Receiver<SlotEvent>,
    cmd_txs: Vec<tokio_mpsc::UnboundedSender<SlotCommand>>,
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
        let num_slots = config.slots.len().max(1).min(4);

        // Recover state from previous session
        let recovery = recover_state(&persistence);
        let mut initial_service_states: HashMap<(SlotId, ServiceId), ServiceState> = HashMap::new();

        // Pre-populate service states from recovery
        for ((slot_id, service_id), _svc_state) in &recovery.alive_services {
            initial_service_states.insert((*slot_id, *service_id), ServiceState::Running);
        }

        if !initial_service_states.is_empty() {
            info!(
                "Recovered {} running services from previous session",
                initial_service_states.len()
            );
        }

        let persistence = std::sync::Arc::new(persistence);

        let (event_tx, event_rx) = mpsc::channel::<SlotEvent>();

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("Failed to create tokio runtime");

        // Allocate ports for all slots: 17 ports per slot
        let total_ports = 17 * num_slots as u16;
        let port_base = portalloc::port_alloc(total_ports).unwrap_or(18000);

        let ctx = cc.egui_ctx.clone();

        // Spawn a supervisor task for each configured slot
        let mut cmd_txs = Vec::with_capacity(num_slots);
        for slot_idx in 0..num_slots {
            persistence.ensure_slot_dirs(slot_idx).ok();

            let (cmd_tx, cmd_rx) = tokio_mpsc::unbounded_channel::<SlotCommand>();
            cmd_txs.push(cmd_tx);

            // Extract recovered services for this slot
            let slot_recovered: HashMap<ServiceId, _> = recovery
                .alive_services
                .iter()
                .filter(|((s, _), _)| *s == slot_idx)
                .map(|((_, svc), state)| (*svc, state.clone()))
                .collect();
            let recovered_opt = if slot_recovered.is_empty() {
                None
            } else {
                Some(slot_recovered)
            };

            let slot_port_base = port_base + (slot_idx as u16 * 17);
            let slot_def = config
                .slots
                .get(slot_idx)
                .cloned()
                .unwrap_or_default();
            let pers_clone = persistence.clone();
            let ev_tx = event_tx.clone();
            let slot_ctx = ctx.clone();
            runtime.spawn(supervisor_task(
                slot_idx,
                slot_def,
                slot_port_base,
                pers_clone,
                ev_tx,
                cmd_rx,
                slot_ctx,
                recovered_opt,
            ));
        }

        // Spawn wallet background task
        let (wallet_cmd_tx, wallet_cmd_rx) = tokio_mpsc::unbounded_channel::<WalletCommand>();
        let mint_url = config
            .preferences
            .mint_url
            .clone()
            .unwrap_or_else(|| format!("http://127.0.0.1:{}", port_base + 10));
        let wallet_event_tx = event_tx.clone();
        let wallet_ctx = ctx.clone();
        runtime.spawn(wallet_task(
            mint_url,
            wallet_event_tx,
            wallet_cmd_rx,
            wallet_ctx,
        ));

        // Spawn config file watcher task
        let watcher_event_tx = event_tx.clone();
        let watcher_ctx = ctx.clone();
        let config_path = persistence.config_path();
        runtime.spawn(config_watcher_task(config_path, watcher_event_tx, watcher_ctx));

        // Spawn remote poller if active slot has an iroh remote node configured
        if let Some(remote_node_id) = config
            .slots
            .first()
            .and_then(|s| s.iroh_remote_node_id.clone())
        {
            let poller_event_tx = event_tx.clone();
            let poller_ctx = ctx.clone();
            runtime.spawn(crate::supervisor::remote_poller::remote_poller_task(
                remote_node_id,
                poller_event_tx,
                0, // active slot defaults to 0
                poller_ctx,
            ));
        }

        // Try to read the local Iroh node ID from the data dir
        let iroh_local_node_id = {
            let iroh_dir = persistence.slot_data_dir(0).join("iroh");
            std::fs::read_to_string(iroh_dir.join("iroh.node_id"))
                .ok()
                .map(|s| s.trim().to_string())
        };

        let initial_view = if initial_service_states.is_empty() {
            ActiveView::Stack
        } else {
            ActiveView::Forge
        };

        Self {
            active_view: initial_view,
            forge_sub_tab: ForgeSubTab::Ingots,
            active_slot: 0,
            num_slots,
            port_base,
            selected_service: Some(ServiceId::Bitcoind),
            config,
            show_slot_config: false,
            service_states: initial_service_states,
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
            remote_metrics: RemoteMetrics::default(),
            iroh_local_node_id,
            persistence,
            service_started_at: HashMap::new(),
            alerts: AlertRing::new(),
            event_rx,
            cmd_txs,
            wallet_cmd_tx,
            _runtime: runtime,
        }
    }

    pub fn send_command(&self, cmd: SlotCommand) {
        // Route command to the correct slot's sender
        let slot_idx = match &cmd {
            SlotCommand::StartService { slot, .. } => *slot,
            SlotCommand::StopService { slot, .. } => *slot,
            SlotCommand::StartAll { slot } => *slot,
            SlotCommand::StopAll { slot } => *slot,
            SlotCommand::RestartSlot(slot) => *slot,
            SlotCommand::RefreshWallet => self.active_slot,
            SlotCommand::SaveShutdownState => {
                // Broadcast to all slots
                for tx in &self.cmd_txs {
                    let _ = tx.send(SlotCommand::SaveShutdownState);
                }
                return;
            }
        };
        if let Some(tx) = self.cmd_txs.get(slot_idx) {
            let _ = tx.send(cmd);
        }
    }

    pub fn send_wallet_command(&self, cmd: WalletCommand) {
        let _ = self.wallet_cmd_tx.send(cmd);
    }

    fn drain_events(&mut self) {
        while let Ok(event) = self.event_rx.try_recv() {
            match event {
                SlotEvent::ServiceStateChanged {
                    slot,
                    service,
                    state,
                } => {
                    let prev_state = self.service_states.get(&(slot, service)).cloned();

                    // Uptime tracking
                    match &state {
                        ServiceState::Running => {
                            self.service_started_at
                                .entry((slot, service))
                                .or_insert_with(Instant::now);
                        }
                        _ => {
                            self.service_started_at.remove(&(slot, service));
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

                    self.service_states.insert((slot, service), state);
                }
                SlotEvent::LogLine {
                    slot: _,
                    service,
                    line,
                } => {
                    self.log_buffer.push(service, line);
                }
                SlotEvent::WalletUpdate(state) => {
                    self.wallet_state = state;
                }
                SlotEvent::Error { slot: _, msg } => {
                    self.last_error = Some(msg);
                }
                SlotEvent::ResourceUpdate {
                    slot,
                    service,
                    stats,
                } => {
                    self.resource_stats.insert((slot, service), stats);
                }
                SlotEvent::ConfigReloaded(new_config) => {
                    self.config = new_config;
                }
                SlotEvent::SyncProgress {
                    slot: _,
                    progress,
                    blocks,
                    headers,
                    synced: _,
                } => {
                    self.sync_status = Some((progress, blocks, headers));
                }
                SlotEvent::RestartRequired {
                    slot,
                    service,
                    reason,
                } => {
                    self.alerts.push(Alert {
                        timestamp: Instant::now(),
                        service,
                        level: AlertLevel::Warning,
                        message: format!("{} requires restart", service.display_name()),
                    });
                    self.restart_required = Some((slot, service, reason));
                }
                SlotEvent::LnOperationResult { success, message } => {
                    self.ln_operation_result = Some((success, message));
                }
                SlotEvent::FundingAddress(address) => {
                    self.funding_address = Some(address);
                }
                SlotEvent::RemoteMetrics { slot: _, metrics } => {
                    self.remote_metrics = metrics;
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

        if self.show_slot_config {
            egui::SidePanel::right("slot_config_panel")
                .min_width(280.0)
                .default_width(320.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        self.render_slot_config_panel(ui);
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
        // Save runtime state on shutdown — daemons keep running
        info!("GUI shutting down, saving runtime state (daemons will continue running)");
        self.send_command(SlotCommand::SaveShutdownState);
        // Give the supervisor tasks a moment to process the save command
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
