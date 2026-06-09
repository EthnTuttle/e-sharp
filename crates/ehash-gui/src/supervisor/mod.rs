pub mod health;
pub mod log_tailer;
pub mod monitor;
pub mod process;
pub mod restart_policy;
pub mod state_machine;

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::Duration;

use anyhow::Result;
use chrono::Utc;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{error, info, warn};

use eframe::egui;

use crate::channels::{SlotCommand, SlotEvent};
use crate::persistence::state::{ServiceRuntimeState, SlotRuntimeState};
use crate::persistence::Persistence;
use crate::supervisor::health::{health_check_port, wait_healthy};
use crate::supervisor::log_tailer::{log_tailer_task, TailerCommand};
use crate::supervisor::monitor::{read_process_stats, ProcessStats};
use crate::supervisor::process::ProcessController;
use crate::supervisor::restart_policy::{RestartPolicy, RestartTracker};
use crate::types::{ServiceId, ServiceState, SlotId};

pub struct SlotSupervisor {
    slot: SlotId,
    port_base: u16,
    persistence: std::sync::Arc<Persistence>,
    processes: HashMap<ServiceId, ProcessController>,
    restart_trackers: HashMap<ServiceId, RestartTracker>,
    event_tx: Sender<SlotEvent>,
    tailer_tx: tokio_mpsc::UnboundedSender<TailerCommand>,
    ctx: egui::Context,
}

impl SlotSupervisor {
    pub fn new(
        slot: SlotId,
        port_base: u16,
        persistence: std::sync::Arc<Persistence>,
        event_tx: Sender<SlotEvent>,
        tailer_tx: tokio_mpsc::UnboundedSender<TailerCommand>,
        ctx: egui::Context,
    ) -> Self {
        Self {
            slot,
            port_base,
            persistence,
            processes: HashMap::new(),
            restart_trackers: HashMap::new(),
            event_tx,
            tailer_tx,
            ctx,
        }
    }

    /// Set the restart policy for a specific service.
    pub fn set_restart_policy(&mut self, service: ServiceId, policy: RestartPolicy) {
        self.restart_trackers
            .insert(service, RestartTracker::new(policy));
    }

    /// Check all processes for death and trigger auto-restart if policy allows.
    /// Returns a list of (service, delay) for services that need restarting.
    pub fn check_deaths(&mut self) -> Vec<(ServiceId, Duration)> {
        let mut to_restart = Vec::new();

        let dead_services: Vec<ServiceId> = self
            .processes
            .iter()
            .filter(|(_, controller)| !controller.is_alive())
            .map(|(service, _)| *service)
            .collect();

        for service in dead_services {
            // Remove the dead process
            self.processes.remove(&service);
            self.emit_state(service, ServiceState::Failed("Process died".into()));

            // Check restart policy
            if let Some(tracker) = self.restart_trackers.get_mut(&service) {
                tracker.record_failure();
                if let Some(delay) = tracker.should_restart() {
                    info!(
                        "{} died, scheduling restart in {:?} (attempt {})",
                        service.display_name(),
                        delay,
                        tracker.consecutive_failures
                    );
                    to_restart.push((service, delay));
                } else {
                    warn!(
                        "{} died but max retries exhausted ({} failures)",
                        service.display_name(),
                        tracker.consecutive_failures
                    );
                }
            } else {
                info!(
                    "{} died with no restart policy, leaving stopped",
                    service.display_name()
                );
            }

            self.save_runtime_state();
        }

        to_restart
    }

    /// Collect resource stats for all running processes.
    pub fn collect_resource_stats(&self) -> Vec<(ServiceId, ProcessStats)> {
        let mut results = Vec::new();
        for (service, controller) in &self.processes {
            if let Some(pid) = controller.pid() {
                if let Some(stats) = read_process_stats(pid) {
                    results.push((*service, stats));
                }
            }
        }
        results
    }

    fn send_event(&self, event: SlotEvent) {
        let _ = self.event_tx.send(event);
        self.ctx.request_repaint();
    }

    fn emit_state(&self, service: ServiceId, state: ServiceState) {
        self.send_event(SlotEvent::ServiceStateChanged {
            slot: self.slot,
            service,
            state,
        });
    }

    pub async fn start_service(&mut self, service: ServiceId) -> Result<()> {
        self.emit_state(service, ServiceState::Starting);

        let logs_dir = self.persistence.slot_logs_dir(self.slot);
        std::fs::create_dir_all(&logs_dir)?;
        let log_file = logs_dir.join(format!("{}.log", service.name()));

        let (cmd, args, env) = self.service_command(service);

        match ProcessController::spawn(service, &cmd, &args, &env, None, log_file.clone()).await {
            Ok(controller) => {
                if let Some(port) = health_check_port(service, self.port_base) {
                    let healthy =
                        wait_healthy(service, port, Duration::from_secs(30)).await;
                    if !healthy {
                        warn!("{} health check failed", service.display_name());
                        self.emit_state(
                            service,
                            ServiceState::Failed("Health check timed out".into()),
                        );
                        return Ok(());
                    }
                }

                // Register log file with tailer
                let _ = self.tailer_tx.send(TailerCommand::Watch {
                    service,
                    path: log_file,
                });

                self.processes.insert(service, controller);
                self.emit_state(service, ServiceState::Running);
                // Record success in restart tracker
                if let Some(tracker) = self.restart_trackers.get_mut(&service) {
                    tracker.record_success();
                }
                self.save_runtime_state();
                info!("{} started successfully", service.display_name());
            }
            Err(e) => {
                error!("Failed to start {}: {}", service.display_name(), e);
                self.emit_state(service, ServiceState::Failed(e.to_string()));
            }
        }

        Ok(())
    }

    pub async fn stop_service(&mut self, service: ServiceId) -> Result<()> {
        self.emit_state(service, ServiceState::Stopping);

        if let Some(mut controller) = self.processes.remove(&service) {
            controller.stop(Duration::from_secs(2)).await?;
        }

        // Unregister log file from tailer
        let _ = self.tailer_tx.send(TailerCommand::Unwatch { service });

        self.emit_state(service, ServiceState::Stopped);
        self.save_runtime_state();
        info!("{} stopped", service.display_name());
        Ok(())
    }

    pub async fn start_all(&mut self) {
        for tier in ServiceId::startup_order() {
            for service in tier {
                if let Err(e) = self.start_service(service).await {
                    self.send_event(SlotEvent::Error {
                        slot: self.slot,
                        msg: format!("Failed to start {}: {}", service.display_name(), e),
                    });
                    return;
                }
            }
        }
    }

    pub async fn stop_all(&mut self) {
        let order = ServiceId::startup_order();
        for tier in order.into_iter().rev() {
            for service in tier {
                if self.processes.contains_key(&service) {
                    if let Err(e) = self.stop_service(service).await {
                        self.send_event(SlotEvent::Error {
                            slot: self.slot,
                            msg: format!("Failed to stop {}: {}", service.display_name(), e),
                        });
                    }
                }
            }
        }
    }

    /// Adopt previously-running processes that survived a GUI restart.
    /// These are tracked by PID only (no Child handle).
    pub fn adopt_processes(
        &mut self,
        services: HashMap<ServiceId, ServiceRuntimeState>,
    ) {
        for (service_id, svc_state) in services {
            let log_file = svc_state.log_file.clone();
            let controller = ProcessController::adopt(service_id, svc_state.pid, log_file.clone());
            self.processes.insert(service_id, controller);
            self.emit_state(service_id, ServiceState::Running);

            // Register log file with tailer for adopted processes too
            let _ = self.tailer_tx.send(TailerCommand::Watch {
                service: service_id,
                path: log_file,
            });

            info!(
                "Adopted {} (PID {}) from previous session",
                service_id.display_name(),
                svc_state.pid
            );
        }
    }

    /// Build a RuntimeState from the current processes map and save it to disk.
    fn save_runtime_state(&self) {
        let data_dir = self.persistence.slot_data_dir(self.slot);

        let mut services = HashMap::new();
        for (service_id, controller) in &self.processes {
            if let Some(pid) = controller.pid() {
                let port = health_check_port(*service_id, self.port_base);
                services.insert(
                    *service_id,
                    ServiceRuntimeState {
                        pid,
                        port,
                        state: ServiceState::Running,
                        log_file: controller.log_file().clone(),
                        started_at: Some(Utc::now()),
                        log_offset: 0,
                    },
                );
            }
        }

        let slot_state = SlotRuntimeState {
            port_base: self.port_base,
            data_dir,
            services,
        };

        let mut state = self.persistence.load_state().unwrap_or_default();
        state.slots.insert(self.slot, slot_state);

        if let Err(e) = self.persistence.save_state(&state) {
            error!("Failed to save runtime state: {}", e);
        }
    }

    /// Save the final runtime state on shutdown (without killing processes).
    pub fn save_shutdown_state(&self) {
        let data_dir = self.persistence.slot_data_dir(self.slot);

        let mut services = HashMap::new();
        for (service_id, controller) in &self.processes {
            if let Some(pid) = controller.pid() {
                if controller.is_alive() {
                    let port = health_check_port(*service_id, self.port_base);
                    services.insert(
                        *service_id,
                        ServiceRuntimeState {
                            pid,
                            port,
                            state: ServiceState::Running,
                            log_file: controller.log_file().clone(),
                            started_at: Some(Utc::now()),
                            log_offset: 0,
                        },
                    );
                }
            }
        }

        let slot_state = SlotRuntimeState {
            port_base: self.port_base,
            data_dir,
            services,
        };

        let mut state = self.persistence.load_state().unwrap_or_default();
        state.slots.insert(self.slot, slot_state);
        state.last_shutdown = Some(Utc::now());

        if let Err(e) = self.persistence.save_state(&state) {
            error!("Failed to save shutdown state: {}", e);
        }
    }

    fn service_command(&self, service: ServiceId) -> (String, Vec<String>, Vec<(&str, String)>) {
        let base = self.port_base;
        let data_dir = self.persistence.slot_data_dir(self.slot);

        match service {
            ServiceId::Bitcoind => (
                "bitcoin-node".to_string(),
                vec![
                    "-regtest".to_string(),
                    format!("-datadir={}", data_dir.join("bitcoind").display()),
                    format!("-rpcport={}", base),
                    format!("-port={}", base + 1),
                    format!("-zmqpubrawblock=tcp://127.0.0.1:{}", base + 3),
                    format!("-zmqpubrawtx=tcp://127.0.0.1:{}", base + 4),
                    "-rpcuser=bitcoin".to_string(),
                    "-rpcpassword=bitcoin".to_string(),
                    "-fallbackfee=0.00001".to_string(),
                    "-txindex=1".to_string(),
                ],
                vec![],
            ),
            ServiceId::EhashMint => (
                "ehash-mint".to_string(),
                vec![
                    "--sv2-port".to_string(),
                    (base + 9).to_string(),
                    "--http-port".to_string(),
                    (base + 10).to_string(),
                    "--data-dir".to_string(),
                    data_dir.join("mint").display().to_string(),
                    "--bitcoind-rpc-url".to_string(),
                    format!("http://bitcoin:bitcoin@127.0.0.1:{}", base),
                ],
                vec![],
            ),
            ServiceId::Mujina => (
                "mujina-minerd".to_string(),
                vec![
                    "--url".to_string(),
                    format!("127.0.0.1:{}", base + 8),
                    "--threads".to_string(),
                    "2".to_string(),
                ],
                vec![],
            ),
            ServiceId::Pool => (
                "pool_sv2".to_string(),
                vec![
                    "--port".to_string(),
                    (base + 5).to_string(),
                ],
                vec![],
            ),
            ServiceId::Jds => (
                "jd_server".to_string(),
                vec![
                    "--port".to_string(),
                    (base + 6).to_string(),
                ],
                vec![],
            ),
            ServiceId::Jdc => (
                "ehash-jdc".to_string(),
                vec![
                    "--port".to_string(),
                    (base + 7).to_string(),
                ],
                vec![],
            ),
            ServiceId::Translator => (
                "ehash-translator".to_string(),
                vec![
                    "--port".to_string(),
                    (base + 8).to_string(),
                ],
                vec![],
            ),
            ServiceId::Lnd => (
                "lnd".to_string(),
                vec![
                    "--bitcoin.regtest".to_string(),
                    format!("--listen=127.0.0.1:{}", base + 13),
                    format!("--rpclisten=127.0.0.1:{}", base + 14),
                    format!("--restlisten=127.0.0.1:{}", base + 15),
                    format!("--lnddir={}", data_dir.join("lnd").display()),
                    "--bitcoin.node=bitcoind".to_string(),
                    format!("--bitcoind.rpchost=127.0.0.1:{}", base),
                    "--bitcoind.rpcuser=bitcoin".to_string(),
                    "--bitcoind.rpcpass=bitcoin".to_string(),
                    format!("--bitcoind.zmqpubrawblock=tcp://127.0.0.1:{}", base + 3),
                    format!("--bitcoind.zmqpubrawtx=tcp://127.0.0.1:{}", base + 4),
                ],
                vec![],
            ),
            ServiceId::Cln => (
                "lightningd".to_string(),
                vec![
                    "--network=regtest".to_string(),
                    format!("--addr=127.0.0.1:{}", base + 16),
                    format!("--lightning-dir={}", data_dir.join("cln").display()),
                    format!("--bitcoin-rpcport={}", base),
                    "--bitcoin-rpcuser=bitcoin".to_string(),
                    "--bitcoin-rpcpassword=bitcoin".to_string(),
                ],
                vec![],
            ),
        }
    }
}

pub async fn supervisor_task(
    slot: SlotId,
    port_base: u16,
    persistence: std::sync::Arc<Persistence>,
    event_tx: Sender<SlotEvent>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<SlotCommand>,
    ctx: egui::Context,
    recovered_services: Option<HashMap<ServiceId, ServiceRuntimeState>>,
) {
    // Spawn the log tailer as a sibling task
    let (tailer_tx, tailer_rx) = tokio_mpsc::unbounded_channel::<TailerCommand>();
    let tailer_event_tx = event_tx.clone();
    let tailer_ctx = ctx.clone();
    tokio::spawn(log_tailer_task(slot, tailer_event_tx, tailer_rx, tailer_ctx));

    let mut supervisor =
        SlotSupervisor::new(slot, port_base, persistence, event_tx.clone(), tailer_tx, ctx.clone());

    // Adopt recovered processes from a previous session
    if let Some(services) = recovered_services {
        supervisor.adopt_processes(services);
    }

    // Death detection interval (2 seconds) and resource monitoring interval (5 seconds)
    let mut death_check = tokio::time::interval(Duration::from_secs(2));
    let mut resource_check = tokio::time::interval(Duration::from_secs(5));
    death_check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    resource_check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            Some(cmd) = cmd_rx.recv() => {
                match cmd {
                    SlotCommand::StartService { service, .. } => {
                        if let Err(e) = supervisor.start_service(service).await {
                            error!("Start service error: {}", e);
                        }
                    }
                    SlotCommand::StopService { service, .. } => {
                        if let Err(e) = supervisor.stop_service(service).await {
                            error!("Stop service error: {}", e);
                        }
                    }
                    SlotCommand::StartAll { .. } => {
                        supervisor.start_all().await;
                    }
                    SlotCommand::StopAll { .. } => {
                        supervisor.stop_all().await;
                    }
                    SlotCommand::RestartSlot(_) => {
                        supervisor.stop_all().await;
                        supervisor.start_all().await;
                    }
                    SlotCommand::RefreshWallet => {
                        // Handled by wallet task, not supervisor
                    }
                    SlotCommand::SaveShutdownState => {
                        supervisor.save_shutdown_state();
                    }
                }
            }
            _ = death_check.tick() => {
                let to_restart = supervisor.check_deaths();
                for (service, delay) in to_restart {
                    tokio::time::sleep(delay).await;
                    info!("Auto-restarting {} for slot {}", service.display_name(), slot);
                    if let Err(e) = supervisor.start_service(service).await {
                        error!("Auto-restart failed for {}: {}", service.display_name(), e);
                    }
                }
            }
            _ = resource_check.tick() => {
                let stats = supervisor.collect_resource_stats();
                for (service, stat) in stats {
                    let _ = event_tx.send(SlotEvent::ResourceUpdate {
                        slot,
                        service,
                        stats: stat,
                    });
                }
                if !supervisor.processes.is_empty() {
                    ctx.request_repaint();
                }
            }
        }
    }
}
