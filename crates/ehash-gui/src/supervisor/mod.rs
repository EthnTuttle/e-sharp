pub mod credentials;
pub mod health;
pub mod log_tailer;
pub mod monitor;
pub mod process;
pub mod restart_policy;
pub mod state_machine;
pub mod sync_gate;
pub mod systemd;

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::Duration;

use anyhow::Result;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{error, info, warn};

use eframe::egui;

use crate::channels::{Command, Event};
use crate::persistence::config::AppConfig;
use crate::supervisor::log_tailer::{log_tailer_task, TailerCommand};
use crate::supervisor::monitor::{read_process_stats, ProcessStats};
use crate::types::{ServiceId, ServiceState};

/// Minimal tracking struct for a running service managed by systemd.
struct ActiveService {
    pid: u32,
}

pub struct Supervisor {
    config: AppConfig,
    active_services: HashMap<ServiceId, ActiveService>,
    event_tx: Sender<Event>,
    tailer_tx: tokio_mpsc::UnboundedSender<TailerCommand>,
    ctx: egui::Context,
}

impl Supervisor {
    pub fn new(
        config: AppConfig,
        event_tx: Sender<Event>,
        tailer_tx: tokio_mpsc::UnboundedSender<TailerCommand>,
        ctx: egui::Context,
    ) -> Self {
        Self {
            config,
            active_services: HashMap::new(),
            event_tx,
            tailer_tx,
            ctx,
        }
    }

    /// Detect services that are already running as systemd units.
    /// Called at startup to re-discover state without requiring persistence.
    pub async fn detect_running(&mut self) {
        for &service in ServiceId::ALL {
            if !self.config.is_enabled(service) {
                continue;
            }

            let unit = self.config.unit_name(service);
            if systemd::is_active(&unit).await {
                if let Some(pid) = systemd::main_pid(&unit).await {
                    self.active_services.insert(service, ActiveService { pid });
                    self.emit_state(service, ServiceState::Running);

                    let _ = self.tailer_tx.send(TailerCommand::Watch {
                        service,
                        unit_name: unit.clone(),
                    });

                    info!(
                        "Detected running {} (unit={}, PID {})",
                        service.display_name(),
                        unit,
                        pid,
                    );
                }
            }
        }
    }

    /// Start a single service via its configured systemd unit.
    pub async fn start_service(&mut self, service: ServiceId) -> Result<()> {
        let unit = self.config.unit_name(service);
        self.emit_state(service, ServiceState::Starting);

        if let Err(e) = systemd::start(&unit).await {
            self.emit_state(service, ServiceState::Failed(e.to_string()));
            return Err(e);
        }

        // Poll for the unit to become active (up to ~3 seconds).
        let mut active = false;
        for _ in 0..6 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if systemd::is_active(&unit).await {
                active = true;
                break;
            }
        }

        if !active {
            let msg = format!("{} did not become active after start", unit);
            self.emit_state(service, ServiceState::Failed(msg.clone()));
            anyhow::bail!(msg);
        }

        let pid = systemd::main_pid(&unit).await.unwrap_or(0);
        self.active_services.insert(service, ActiveService { pid });

        let _ = self.tailer_tx.send(TailerCommand::Watch {
            service,
            unit_name: unit,
        });

        self.emit_state(service, ServiceState::Running);
        info!("{} started (PID {})", service.display_name(), pid);
        Ok(())
    }

    /// Stop a single service via its configured systemd unit.
    pub async fn stop_service(&mut self, service: ServiceId) -> Result<()> {
        let unit = self.config.unit_name(service);
        self.emit_state(service, ServiceState::Stopping);

        systemd::stop(&unit).await?;
        self.active_services.remove(&service);

        let _ = self.tailer_tx.send(TailerCommand::Unwatch { service });

        self.emit_state(service, ServiceState::Stopped);
        info!("{} stopped", service.display_name());
        Ok(())
    }

    /// Check all tracked services for unexpected death.
    pub async fn check_deaths(&mut self) {
        let services: Vec<ServiceId> = self.active_services.keys().copied().collect();

        for service in services {
            let unit = self.config.unit_name(service);
            if !systemd::is_active(&unit).await {
                self.active_services.remove(&service);
                self.emit_state(service, ServiceState::Failed("Process died".into()));
                warn!("{} is no longer active", service.display_name());

                let _ = self.tailer_tx.send(TailerCommand::Unwatch { service });
            }
        }
    }

    /// Collect resource stats for all running services.
    pub fn collect_resource_stats(&self) -> Vec<(ServiceId, ProcessStats)> {
        let mut results = Vec::new();
        for (service, active) in &self.active_services {
            if let Some(stats) = read_process_stats(active.pid) {
                results.push((*service, stats));
            }
        }
        results
    }

    /// Start all enabled services in startup order, skipping already-running ones.
    pub async fn start_all(&mut self) {
        for tier in ServiceId::startup_order() {
            for service in tier {
                if !self.config.is_enabled(service) {
                    continue;
                }
                if self.active_services.contains_key(&service) {
                    continue;
                }
                if let Err(e) = self.start_service(service).await {
                    self.send_event(Event::Error {
                        msg: format!("Failed to start {}: {}", service.display_name(), e),
                    });
                    return;
                }
            }
        }
    }

    /// Stop all running services in reverse startup order.
    pub async fn stop_all(&mut self) {
        let order = ServiceId::startup_order();
        for tier in order.into_iter().rev() {
            for service in tier {
                if self.active_services.contains_key(&service) {
                    if let Err(e) = self.stop_service(service).await {
                        self.send_event(Event::Error {
                            msg: format!("Failed to stop {}: {}", service.display_name(), e),
                        });
                    }
                }
            }
        }
    }

    fn send_event(&self, event: Event) {
        let _ = self.event_tx.send(event);
        self.ctx.request_repaint();
    }

    fn emit_state(&self, service: ServiceId, state: ServiceState) {
        self.send_event(Event::ServiceStateChanged { service, state });
    }
}

/// Main supervisor task. Owns the Supervisor and drives it from commands and timers.
pub async fn supervisor_task(
    config: AppConfig,
    event_tx: Sender<Event>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<Command>,
    ctx: egui::Context,
) {
    // Spawn the log tailer as a sibling task.
    let (tailer_tx, tailer_rx) = tokio_mpsc::unbounded_channel::<TailerCommand>();
    let tailer_event_tx = event_tx.clone();
    let tailer_ctx = ctx.clone();
    tokio::spawn(log_tailer_task(tailer_event_tx, tailer_rx, tailer_ctx));

    let mut supervisor = Supervisor::new(config, event_tx.clone(), tailer_tx, ctx.clone());

    // Detect any services already running from a previous session.
    supervisor.detect_running().await;

    // Timers for periodic checks.
    let mut death_check = tokio::time::interval(Duration::from_secs(2));
    let mut resource_check = tokio::time::interval(Duration::from_secs(5));
    death_check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    resource_check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            Some(cmd) = cmd_rx.recv() => {
                match cmd {
                    Command::StartService(service) => {
                        if let Err(e) = supervisor.start_service(service).await {
                            error!("Start service error: {}", e);
                        }
                    }
                    Command::StopService(service) => {
                        if let Err(e) = supervisor.stop_service(service).await {
                            error!("Stop service error: {}", e);
                        }
                    }
                    Command::RestartService(service) => {
                        let _ = supervisor.stop_service(service).await;
                        if let Err(e) = supervisor.start_service(service).await {
                            error!("Restart service error: {}", e);
                        }
                    }
                    Command::StartAll => {
                        supervisor.start_all().await;
                    }
                    Command::StopAll => {
                        supervisor.stop_all().await;
                    }
                    Command::RefreshWallet | Command::SaveShutdownState => {
                        // Not handled by supervisor.
                    }
                }
            }
            _ = death_check.tick() => {
                supervisor.check_deaths().await;
            }
            _ = resource_check.tick() => {
                let stats = supervisor.collect_resource_stats();
                for (service, stat) in stats {
                    let _ = event_tx.send(Event::ResourceUpdate { service, stats: stat });
                }
                if !supervisor.active_services.is_empty() {
                    ctx.request_repaint();
                }
            }
        }
    }
}
