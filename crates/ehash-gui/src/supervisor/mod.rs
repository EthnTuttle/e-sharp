pub mod backend;
pub mod discovery;
pub mod endpoints;
pub mod log_tailer;
pub mod metrics_poller;
pub mod monitor;
pub mod rpc_check;
pub mod ssh;
pub mod systemd;
pub mod tunnel;
pub mod unit_gen;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use openssh::Session;
use tokio::sync::mpsc as tokio_mpsc;
use tokio::sync::watch;
use tracing::{error, info, warn};

use eframe::egui;

use crate::channels::{Command, Event};
use crate::persistence::config::AppConfig;
use crate::supervisor::backend::{op_timeout, RemoteConn, RemoteOutcome};
use crate::supervisor::endpoints::{BitcoindTarget, CookieSource, Endpoints};
use crate::supervisor::log_tailer::{log_tailer_task, TailerCommand};
use crate::supervisor::metrics_poller::{metrics_poller_task, PollerConfig};
use crate::supervisor::tunnel::{TunnelKey, TunnelManager};
use crate::supervisor::monitor::{read_process_stats, ProcessStats};
use crate::supervisor::systemd::UnitFileState;
use crate::types::{ServiceId, ServiceState};
use crate::ui::setup_wizard::Role;

/// Upper bound on the whole post-connect remote bring-up (all port-forwards +
/// cookie fetch) so a host that finishes the SSH handshake and then black-holes
/// cannot starve the supervisor's `select!` loop.
const REMOTE_BRINGUP_TIMEOUT: Duration = Duration::from_secs(12);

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
    /// SSH connection manager for the remote host; `Some` iff `remote_host` set.
    remote: Option<RemoteConn>,
    /// Remote services currently shown as `Unreachable` (swept by `mark_host_down`).
    /// Used to emit the `Unreachable → Stopped/Running` recovery transition exactly
    /// once when the host answers again, without spamming state per health tick.
    unreachable: std::collections::HashSet<ServiceId>,
    /// SSH port-forwards for the remote data plane (metrics/wallet endpoints).
    tunnels: TunnelManager,
    /// Publishes effective data-plane endpoints to the poller + wallet tasks.
    ep_tx: watch::Sender<Endpoints>,
    /// Cached `user:pass` cookie fetched from the remote bitcoind over SSH.
    remote_cookie: Option<String>,
}

impl Supervisor {
    pub fn new(
        config: AppConfig,
        event_tx: Sender<Event>,
        tailer_tx: tokio_mpsc::UnboundedSender<TailerCommand>,
        ctx: egui::Context,
        ep_tx: watch::Sender<Endpoints>,
    ) -> Self {
        let remote = config.remote_host.clone().map(RemoteConn::new);
        let mut sup = Self {
            config,
            active_services: HashMap::new(),
            event_tx,
            tailer_tx,
            ctx,
            remote,
            unreachable: std::collections::HashSet::new(),
            tunnels: TunnelManager::new(),
            ep_tx,
            remote_cookie: None,
        };
        // Publish once so local services light up before any SSH connect.
        sup.publish_endpoints();
        sup
    }

    /// Ensure a live remote session, publishing host health + handing the
    /// session to the tailer on a fresh connect. Returns `None` while the host
    /// is unreachable / in backoff.
    async fn ensure_remote(&mut self) -> Option<Arc<Session>> {
        let session = self.remote.as_mut()?.session().await;
        // `take_just_connected` is only true right after a successful connect.
        let just_connected = self
            .remote
            .as_mut()
            .map(|rc| rc.take_just_connected())
            .unwrap_or(false);
        if just_connected {
            if let Some(arc) = session.clone() {
                let _ = self
                    .tailer_tx
                    .send(TailerCommand::SetRemoteSession(Some(arc.clone())));
                // Bring up data-plane tunnels + fetch the remote bitcoind cookie
                // on this fresh mux. Bound the WHOLE bring-up (up to 5 forwards +
                // cookie, each internally timed) so a host that completes the SSH
                // handshake but then black-holes cannot stall the supervisor's
                // select! loop (and thus local service control) for ~48s.
                let _ = tokio::time::timeout(REMOTE_BRINGUP_TIMEOUT, async {
                    self.tunnels.establish_all(&arc, &self.config).await;
                    self.refresh_remote_cookie(&arc).await;
                })
                .await;
            }
            self.set_host_reachable(true);
            self.publish_endpoints();
        }
        session
    }

    /// A remote op fully succeeded: the host is healthy, so reset the reconnect
    /// backoff to its minimum.
    fn mark_remote_ok(&mut self) {
        if let Some(rc) = self.remote.as_mut() {
            rc.mark_ok();
        }
    }

    /// Publish a host-health transition (edge-debounced against `last_reachable`).
    fn set_host_reachable(&mut self, reachable: bool) {
        let host = match self.remote.as_mut() {
            Some(rc) if rc.last_reachable != Some(reachable) => {
                rc.last_reachable = Some(reachable);
                rc.host().to_string()
            }
            _ => return,
        };
        self.send_event(Event::RemoteHostHealth { host, reachable });
    }

    /// The remote host is unreachable: drop the session, notify the tailer, and
    /// mark every enabled remote service `Unreachable`.
    fn mark_host_down(&mut self) {
        if let Some(rc) = self.remote.as_mut() {
            rc.invalidate();
        }
        // The mux is gone: its port-forwards die with it. Drop bookkeeping and
        // clear the cached cookie so endpoints publish as unavailable.
        self.tunnels.forget_all();
        self.remote_cookie = None;
        self.set_host_reachable(false);
        let _ = self.tailer_tx.send(TailerCommand::SetRemoteSession(None));
        for &service in ServiceId::ALL {
            if self.config.is_enabled(service) && self.config.is_remote(service) {
                self.active_services.remove(&service);
                let _ = self.tailer_tx.send(TailerCommand::Unwatch { service });
                // emit_state records the service in `self.unreachable`.
                self.emit_state(service, ServiceState::Unreachable);
            }
        }
        self.publish_endpoints();
    }

    /// Compute the effective data-plane endpoints and publish them to the
    /// poller + wallet tasks. Remote endpoints resolve to their local tunnel
    /// port only while that tunnel is active; otherwise `None` (consumers blank).
    fn publish_endpoints(&mut self) {
        // Local-derived endpoints (URLs, ports, local cookie) for local services.
        let local = PollerConfig::from_env(
            self.config.env_file.as_deref(),
            self.config.mint_url.as_deref(),
        );

        // bitcoind
        let bitcoind = if self.config.is_remote(ServiceId::Bitcoind) {
            if self.tunnels.is_active(TunnelKey::Bitcoind) {
                self.remote_cookie.clone().map(|c| BitcoindTarget {
                    url: format!("http://127.0.0.1:{}", tunnel::LOCAL_BITCOIND),
                    cookie: CookieSource::Inline(c),
                })
            } else {
                None
            }
        } else {
            local.bitcoind_rpc_url.clone().map(|url| BitcoindTarget {
                url,
                cookie: local
                    .bitcoind_cookie_path
                    .clone()
                    .map(CookieSource::LocalPath)
                    .unwrap_or_else(|| CookieSource::Inline(String::new())),
            })
        };

        // SV2 monitoring ports (JDC, Translator)
        let jdc_monitoring = self.mon_port(
            ServiceId::Jdc,
            TunnelKey::JdcMon,
            tunnel::LOCAL_JDC,
            local.jdc_monitoring_port,
        );
        let translator_monitoring = self.mon_port(
            ServiceId::Translator,
            TunnelKey::TransMon,
            tunnel::LOCAL_TRANS,
            local.translator_monitoring_port,
        );

        // Mint (public Cashu API) + LDK admin (cdk-ldk-node web server on a
        // separate loopback port). Each has its own forward; ldk_web_port points
        // at the LDK admin server that serves the /api/* Lightning endpoints.
        let (mint_url, mint_http_display_port) =
            if self.config.is_remote(ServiceId::EhashMint) {
                if self.tunnels.is_active(TunnelKey::Mint) {
                    (
                        Some(format!("http://127.0.0.1:{}", tunnel::LOCAL_MINT)),
                        Some(self.config.remote_ports.mint_http),
                    )
                } else {
                    (None, None)
                }
            } else {
                let m = local.mint_url.clone();
                let real = m.as_deref().and_then(parse_port);
                (m, real)
            };
        let ldk_web_port = if self.config.is_remote(ServiceId::EhashMint) {
            self.tunnels
                .is_active(TunnelKey::Ldk)
                .then_some(tunnel::LOCAL_LDK)
        } else {
            // Local mint: cdk-ldk-node's web server sits at mint_http + 2 by convention.
            local.mint_url.as_deref().and_then(parse_port).map(|p| p + 2)
        };

        // The authority pubkey is parsed from the LOCAL JDC config, so only
        // attribute it to a LOCAL JDC — never a remote one (whose real key lives
        // on the remote host).
        let jdc_authority_pubkey = if self.config.is_remote(ServiceId::Jdc) {
            None
        } else {
            local.jdc_authority_pubkey.clone()
        };

        let ep = Endpoints {
            bitcoind,
            jdc_monitoring,
            translator_monitoring,
            mint_url,
            mint_http_display_port,
            ldk_web_port,
            jdc_authority_pubkey,
        };

        self.ep_tx.send_if_modified(|cur| {
            if *cur != ep {
                *cur = ep;
                true
            } else {
                false
            }
        });
    }

    /// True if any enabled service is remote (i.e. there is a data plane to
    /// tunnel + a cookie/forwards to maintain).
    fn any_remote_data_plane(&self) -> bool {
        ServiceId::ALL
            .iter()
            .any(|&s| self.config.is_enabled(s) && self.config.is_remote(s))
    }

    /// Resolve the effective monitoring port for an SV2 service: tunnel port when
    /// remote+active, `None` when remote+down, the local port otherwise.
    fn mon_port(
        &self,
        service: ServiceId,
        key: TunnelKey,
        local_tunnel_port: u16,
        local_port: u16,
    ) -> Option<u16> {
        if self.config.is_remote(service) {
            self.tunnels.is_active(key).then_some(local_tunnel_port)
        } else {
            Some(local_port)
        }
    }

    /// Fetch the remote bitcoind cookie (`user:pass`) over the SSH session so
    /// tunneled RPC can authenticate. Leaves the prior value on failure.
    async fn refresh_remote_cookie(&mut self, session: &Session) {
        if !self.config.is_remote(ServiceId::Bitcoind) {
            return;
        }
        let path = self
            .config
            .remote_bitcoind_cookie_path
            .clone()
            .unwrap_or_else(|| "~/.bitcoin/.cookie".to_string());
        // Use a shell so a leading `~` expands on the remote host.
        let out = op_timeout(async {
            session
                .shell(format!("cat {}", path))
                .output()
                .await
                .map_err(anyhow::Error::from)
        })
        .await;
        if let Ok(o) = out {
            if o.status.success() {
                let c = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if c.contains(':') {
                    self.remote_cookie = Some(c);
                }
            }
        }
    }

    /// Send the appropriate tailer watch command for a service based on location.
    fn watch_service(&self, service: ServiceId, unit_name: String) {
        let cmd = if self.config.is_remote(service) {
            TailerCommand::WatchRemote { service, unit_name }
        } else {
            TailerCommand::Watch { service, unit_name }
        };
        let _ = self.tailer_tx.send(cmd);
    }

    // ---- per-op dispatch: local ops never yield Transport ----

    async fn op_start(&mut self, service: ServiceId, unit: &str) -> RemoteOutcome<()> {
        if self.config.is_remote(service) {
            let Some(s) = self.ensure_remote().await else {
                return RemoteOutcome::Transport;
            };
            match op_timeout(ssh::ssh_start_unit(&s, unit)).await {
                // Transport OK, unit started.
                Ok(Ok(())) => {
                    self.mark_remote_ok();
                    RemoteOutcome::Ok(())
                }
                // Transport OK, but systemctl exited non-zero: a unit failure,
                // NOT a dead host.
                Ok(Err(_stderr)) => {
                    self.mark_remote_ok();
                    RemoteOutcome::UnitError
                }
                // Transport failed / timed out.
                Err(()) => RemoteOutcome::Transport,
            }
        } else {
            match systemd::start(unit).await {
                Ok(()) => RemoteOutcome::Ok(()),
                Err(_) => RemoteOutcome::UnitError,
            }
        }
    }

    async fn op_stop(&mut self, service: ServiceId, unit: &str) -> RemoteOutcome<()> {
        if self.config.is_remote(service) {
            let Some(s) = self.ensure_remote().await else {
                return RemoteOutcome::Transport;
            };
            match op_timeout(ssh::ssh_stop_unit(&s, unit)).await {
                Ok(Ok(())) => {
                    self.mark_remote_ok();
                    RemoteOutcome::Ok(())
                }
                Ok(Err(_stderr)) => {
                    self.mark_remote_ok();
                    RemoteOutcome::UnitError
                }
                Err(()) => RemoteOutcome::Transport,
            }
        } else {
            match systemd::stop(unit).await {
                Ok(()) => RemoteOutcome::Ok(()),
                Err(_) => RemoteOutcome::UnitError,
            }
        }
    }

    async fn op_is_active(&mut self, service: ServiceId, unit: &str) -> RemoteOutcome<bool> {
        if self.config.is_remote(service) {
            let Some(s) = self.ensure_remote().await else {
                return RemoteOutcome::Transport;
            };
            match op_timeout(ssh::ssh_is_active(&s, unit)).await {
                Ok(v) => {
                    self.mark_remote_ok();
                    RemoteOutcome::Ok(v)
                }
                Err(()) => RemoteOutcome::Transport,
            }
        } else {
            RemoteOutcome::Ok(systemd::is_active(unit).await)
        }
    }

    async fn op_active_state(
        &mut self,
        service: ServiceId,
        unit: &str,
    ) -> RemoteOutcome<Option<String>> {
        if self.config.is_remote(service) {
            let Some(s) = self.ensure_remote().await else {
                return RemoteOutcome::Transport;
            };
            match op_timeout(ssh::ssh_active_state_res(&s, unit)).await {
                Ok(v) => {
                    self.mark_remote_ok();
                    RemoteOutcome::Ok(v)
                }
                Err(()) => RemoteOutcome::Transport,
            }
        } else {
            RemoteOutcome::Ok(systemd::active_state(unit).await)
        }
    }

    async fn op_pid(&mut self, service: ServiceId, unit: &str) -> RemoteOutcome<Option<u32>> {
        if self.config.is_remote(service) {
            let Some(s) = self.ensure_remote().await else {
                return RemoteOutcome::Transport;
            };
            match op_timeout(ssh::ssh_get_pid(&s, unit)).await {
                Ok(v) => {
                    self.mark_remote_ok();
                    RemoteOutcome::Ok(v)
                }
                Err(()) => RemoteOutcome::Transport,
            }
        } else {
            RemoteOutcome::Ok(systemd::main_pid(unit).await)
        }
    }

    /// Detect services that are already running (or failing) as systemd units.
    /// Called at startup to re-discover state without requiring persistence.
    pub async fn detect_running(&mut self) {
        let mut host_down = false;

        for &service in ServiceId::ALL {
            if !self.config.is_enabled(service) {
                continue;
            }

            if host_down && self.config.is_remote(service) {
                continue;
            }

            let unit = self.config.unit_name(service);
            let state = match self.op_active_state(service, &unit).await {
                RemoteOutcome::Ok(s) => s,
                // Host offline: sweep all remote services to Unreachable once, then
                // skip remaining remote units this pass.
                RemoteOutcome::Transport => {
                    self.mark_host_down();
                    host_down = true;
                    continue;
                }
                // Local systemctl error: treat as not-running.
                RemoteOutcome::UnitError => None,
            };

            match state.as_deref() {
                Some("active") => {
                    if let RemoteOutcome::Ok(Some(pid)) = self.op_pid(service, &unit).await {
                        self.active_services.insert(service, ActiveService { pid });
                        self.emit_state(service, ServiceState::Running);

                        self.watch_service(service, unit.clone());

                        info!(
                            "Detected running {} (unit={}, PID {})",
                            service.display_name(),
                            unit,
                            pid,
                        );
                    }
                }
                Some("failed") | Some("activating") => {
                    self.emit_state(
                        service,
                        ServiceState::Failed("service failed — check logs".into()),
                    );

                    self.watch_service(service, unit.clone());

                    warn!(
                        "Detected failed/restarting {} (unit={})",
                        service.display_name(),
                        unit,
                    );
                }
                _ => {}
            }
        }
    }

    /// Start a single service via its configured systemd unit.
    pub async fn start_service(&mut self, service: ServiceId) -> Result<()> {
        if service == ServiceId::Translator && !wallet_exists() {
            let msg = "Cannot start translator: no wallet configured (run setup wizard first)";
            self.emit_state(service, ServiceState::Failed(msg.into()));
            anyhow::bail!(msg);
        }

        let unit = self.config.unit_name(service);
        self.emit_state(service, ServiceState::Starting);

        match self.op_start(service, &unit).await {
            RemoteOutcome::Ok(()) => {}
            RemoteOutcome::Transport => {
                // Remote host is down: mark Unreachable but do NOT return Err —
                // a down remote must not abort a local start_all chain.
                self.mark_host_down();
                return Ok(());
            }
            RemoteOutcome::UnitError => {
                let msg = format!("failed to start {}", unit);
                self.emit_state(service, ServiceState::Failed(msg.clone()));
                anyhow::bail!(msg);
            }
        }

        // Poll for the unit to become active (up to ~3 seconds).
        let mut active = false;
        for _ in 0..6 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            match self.op_is_active(service, &unit).await {
                RemoteOutcome::Ok(true) => {
                    active = true;
                    break;
                }
                RemoteOutcome::Ok(false) | RemoteOutcome::UnitError => {}
                RemoteOutcome::Transport => {
                    self.mark_host_down();
                    return Ok(());
                }
            }
        }

        if !active {
            let msg = format!("{} did not become active after start", unit);
            self.emit_state(service, ServiceState::Failed(msg.clone()));
            anyhow::bail!(msg);
        }

        let pid = match self.op_pid(service, &unit).await {
            RemoteOutcome::Ok(pid) => pid.unwrap_or(0),
            RemoteOutcome::Transport => {
                self.mark_host_down();
                return Ok(());
            }
            RemoteOutcome::UnitError => 0,
        };
        self.active_services.insert(service, ActiveService { pid });

        self.watch_service(service, unit);

        self.emit_state(service, ServiceState::Running);
        info!("{} started (PID {})", service.display_name(), pid);
        Ok(())
    }

    /// Stop a single service via its configured systemd unit.
    pub async fn stop_service(&mut self, service: ServiceId) -> Result<()> {
        let unit = self.config.unit_name(service);
        self.emit_state(service, ServiceState::Stopping);

        match self.op_stop(service, &unit).await {
            RemoteOutcome::Ok(()) => {}
            RemoteOutcome::Transport => {
                self.mark_host_down();
                return Ok(());
            }
            RemoteOutcome::UnitError => {
                let msg = format!("failed to stop {}", unit);
                self.emit_state(service, ServiceState::Failed(msg.clone()));
                anyhow::bail!(msg);
            }
        }
        self.active_services.remove(&service);

        let _ = self.tailer_tx.send(TailerCommand::Unwatch { service });

        self.emit_state(service, ServiceState::Stopped);
        info!("{} stopped", service.display_name());
        Ok(())
    }

    /// Reset the mint database wherever the mint actually runs: over SSH when the
    /// mint is a remote-managed service, on the local filesystem otherwise. This
    /// prevents a bigdeal-style deployment from reporting a false "success" while
    /// deleting nothing (the mint DB lives on the remote host, not the GUI box).
    async fn reset_mint_db_routed(&mut self) -> Result<String> {
        if self.config.is_remote(ServiceId::EhashMint) {
            match self.ensure_remote().await {
                Some(session) => reset_mint_db_remote(&session).await,
                None => {
                    self.mark_host_down();
                    anyhow::bail!(
                        "Mint is managed remotely but the host is unreachable — DB not reset."
                    );
                }
            }
        } else {
            reset_mint_db_local().await
        }
    }

    /// Check all enabled services for state changes (deaths and recoveries).
    pub async fn check_health(&mut self) {
        // Once we detect the remote host is down this tick, skip further remote
        // probes (mark_host_down already swept them to Unreachable) but keep
        // checking local services — they must not be starved by a dead host.
        let mut host_down = false;

        for &service in ServiceId::ALL {
            if !self.config.is_enabled(service) {
                continue;
            }

            if host_down && self.config.is_remote(service) {
                continue;
            }

            let unit = self.config.unit_name(service);

            let is_active = match self.op_is_active(service, &unit).await {
                RemoteOutcome::Ok(v) => v,
                // Host offline: sweep ALL remote services to Unreachable once, then
                // skip remaining remote probes this tick (avoids N reconnects).
                RemoteOutcome::Transport => {
                    self.mark_host_down();
                    host_down = true;
                    continue;
                }
                // Local systemctl error: treat as inactive.
                RemoteOutcome::UnitError => false,
            };

            // The host answered (Ok above), so this remote service is no longer
            // Unreachable. If it comes back inactive/untracked, the recovery
            // branch below emits nothing, so clear the stale Unreachable → Stopped
            // here (once) — otherwise the badge would be stuck with Start disabled.
            let was_unreachable = self.unreachable.remove(&service);

            let is_tracked = self.active_services.contains_key(&service);

            if is_tracked {
                // Check for unexpected death (host is up, unit is down → Failed).
                if !is_active {
                    self.active_services.remove(&service);
                    self.emit_state(service, ServiceState::Failed("Process died".into()));
                    warn!("{} is no longer active", service.display_name());
                    let _ = self.tailer_tx.send(TailerCommand::Unwatch { service });
                }
            } else {
                // Check for recovery (service came up since last check).
                if is_active {
                    if let RemoteOutcome::Ok(Some(pid)) = self.op_pid(service, &unit).await {
                        self.active_services.insert(service, ActiveService { pid });
                        self.emit_state(service, ServiceState::Running);
                        self.watch_service(service, unit.clone());
                        info!("{} recovered (PID {})", service.display_name(), pid);
                    }
                } else if was_unreachable {
                    // Host recovered but the unit is genuinely stopped: clear the
                    // stale Unreachable so Start becomes available again.
                    self.emit_state(service, ServiceState::Stopped);
                    info!("{} reachable again (stopped)", service.display_name());
                }
            }
        }
    }

    /// Collect resource stats for all running services.
    pub fn collect_resource_stats(&self) -> Vec<(ServiceId, ProcessStats)> {
        let mut results = Vec::new();
        for (service, active) in &self.active_services {
            // Remote PIDs index the remote host's /proc, not ours — skip them.
            if self.config.is_remote(*service) {
                continue;
            }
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

    fn emit_state(&mut self, service: ServiceId, state: ServiceState) {
        // Keep the Unreachable tracking set consistent: any transition to a
        // concrete state clears the flag; a transition *to* Unreachable sets it.
        match state {
            ServiceState::Unreachable => {
                self.unreachable.insert(service);
            }
            _ => {
                self.unreachable.remove(&service);
            }
        }
        self.send_event(Event::ServiceStateChanged { service, state });
    }
}

/// Main supervisor task. Owns the Supervisor and drives it from commands and timers.
pub async fn supervisor_task(
    config: AppConfig,
    event_tx: Sender<Event>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<Command>,
    ctx: egui::Context,
    ep_tx: watch::Sender<Endpoints>,
) {
    // Spawn the log tailer as a sibling task.
    let (tailer_tx, tailer_rx) = tokio_mpsc::unbounded_channel::<TailerCommand>();
    let tailer_event_tx = event_tx.clone();
    let tailer_ctx = ctx.clone();
    tokio::spawn(log_tailer_task(tailer_event_tx, tailer_rx, tailer_ctx));

    // Spawn the structured metrics poller as a sibling task. It reads its
    // targets from the endpoints watch channel the supervisor publishes.
    let poller_event_tx = event_tx.clone();
    let poller_ctx = ctx.clone();
    tokio::spawn(metrics_poller_task(ep_tx.subscribe(), poller_event_tx, poller_ctx));

    let mut supervisor =
        Supervisor::new(config, event_tx.clone(), tailer_tx, ctx.clone(), ep_tx);

    // Detect any services already running from a previous session.
    supervisor.detect_running().await;

    // Timers for periodic checks.
    let mut death_check = tokio::time::interval(Duration::from_secs(2));
    let mut resource_check = tokio::time::interval(Duration::from_secs(5));
    let mut cookie_tick = tokio::time::interval(Duration::from_secs(30));
    death_check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    resource_check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    cookie_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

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
                    Command::SaveShutdownState => {
                        // Not handled by supervisor.
                    }
                    Command::ConfigChanged(cfg) => {
                        let host_changed = supervisor.config.remote_host != cfg.remote_host
                            || supervisor.config.remote_services != cfg.remote_services;
                        let ports_changed = supervisor.config.remote_ports != cfg.remote_ports
                            || supervisor.config.remote_bitcoind_cookie_path
                                != cfg.remote_bitcoind_cookie_path;
                        let old = std::mem::replace(&mut supervisor.config, cfg);
                        if host_changed {
                            // Topology changed: drop the old mux (its forwards die
                            // with it) and rebuild the connection manager + tunnels.
                            let _ = supervisor
                                .tailer_tx
                                .send(TailerCommand::SetRemoteSession(None));
                            supervisor.tunnels.forget_all();
                            supervisor.remote_cookie = None;
                            supervisor.remote =
                                supervisor.config.remote_host.clone().map(RemoteConn::new);
                        } else if ports_changed {
                            // Same host, live mux: close every forward whose port
                            // pair changed (or is no longer wanted) using its OLD
                            // triple, then (re)establish the wanted set so a pure
                            // port-value edit actually re-points the forward.
                            if let Some(arc) = supervisor.ensure_remote().await {
                                for (key, local, remote) in
                                    tunnel::keys_to_reclose(&old, &supervisor.config)
                                {
                                    supervisor
                                        .tunnels
                                        .close(&arc, key, local, remote)
                                        .await;
                                }
                                supervisor.tunnels.establish_all(&arc, &supervisor.config).await;
                                supervisor.refresh_remote_cookie(&arc).await;
                            }
                        }
                        // Publish endpoints (local URL/port changes propagate too)
                        // and re-derive service state under the new topology.
                        supervisor.publish_endpoints();
                        supervisor.detect_running().await;
                    }
                    Command::RunSetupDetection => {
                        let needed = detect_setup_needed().await;
                        let _ = event_tx.send(Event::SetupNeeded(needed));
                        ctx.request_repaint();
                    }
                    Command::DiscoverBinaries { names } => {
                        for name in names {
                            let info = discovery::locate_binary(&name).await;
                            let _ = event_tx.send(Event::BinaryDiscovered {
                                name,
                                info,
                            });
                            ctx.request_repaint();
                        }
                    }
                    Command::DetectCookiePath => {
                        let path = rpc_check::detect_cookie_path(None).await;
                        let _ = event_tx.send(Event::CookiePathDetected(path));
                        ctx.request_repaint();
                    }
                    Command::TestBitcoindRpc { url, cookie_path } => {
                        let result = rpc_check::check_bitcoind_rpc(
                            &url,
                            cookie_path.as_deref(),
                        ).await;
                        let _ = event_tx.send(Event::BitcoindRpcResult(
                            result.map_err(|e| e.to_string())
                        ));
                        ctx.request_repaint();
                    }
                    Command::TestIrohConnection { node_id, relay_url: _ } => {
                        let result = test_iroh_connection(&node_id).await;
                        let _ = event_tx.send(Event::IrohConnectionResult(
                            result.map_err(|e| e.to_string())
                        ));
                        ctx.request_repaint();
                    }
                    Command::TestTpConnection { address } => {
                        let result = test_tp_sv2_connection(&address).await;
                        let _ = event_tx.send(Event::TpConnectionResult(
                            result.map_err(|e| e.to_string())
                        ));
                        ctx.request_repaint();
                    }
                    Command::TestTpIpc { network, data_dir } => {
                        let result = test_tp_ipc(&network, &data_dir).await;
                        let _ = event_tx.send(Event::TpConnectionResult(
                            result.map_err(|e| e.to_string())
                        ));
                        ctx.request_repaint();
                    }
                    Command::CheckBitcoinIpc { network, data_dir } => {
                        let diagnosis = check_bitcoin_ipc_service(&network, &data_dir).await;
                        let _ = event_tx.send(Event::BitcoinIpcCheckResult(diagnosis));
                        ctx.request_repaint();
                    }
                    Command::EnableBitcoinIpc { service_path, bitcoin_node_bin } => {
                        let result = enable_bitcoin_ipc(&service_path, &bitcoin_node_bin).await;
                        let _ = event_tx.send(Event::BitcoinIpcEnableResult(
                            result.map_err(|e| e.to_string())
                        ));
                        ctx.request_repaint();
                    }
                    Command::RestartBitcoinNode => {
                        let result = restart_bitcoin_node().await;
                        if let Err(e) = result {
                            let _ = event_tx.send(Event::Error { msg: format!("Failed to restart bitcoin-node: {}", e) });
                        }
                        ctx.request_repaint();
                    }
                    Command::ResetWalletDb => {
                        // Stop translator — it can't run without a wallet identity
                        let _ = supervisor.stop_service(ServiceId::Translator).await;
                        let result = reset_wallet_db().await;
                        let (success, message) = match result {
                            Ok(msg) => {
                                remove_setup_complete_marker();
                                let _ = event_tx.send(Event::SetupNeeded(true));
                                (true, msg)
                            }
                            Err(e) => (false, format!("Failed: {}", e)),
                        };
                        let _ = event_tx.send(Event::DbResetResult { success, message });
                        ctx.request_repaint();
                    }
                    Command::ResetMintDb => {
                        // Stop mint first
                        let _ = supervisor.stop_service(ServiceId::EhashMint).await;
                        let result = supervisor.reset_mint_db_routed().await;
                        let (success, message) = match result {
                            Ok(msg) => {
                                remove_setup_complete_marker();
                                let _ = event_tx.send(Event::SetupNeeded(true));
                                (true, msg)
                            }
                            Err(e) => (false, format!("Failed: {}", e)),
                        };
                        let _ = event_tx.send(Event::DbResetResult { success, message });
                        ctx.request_repaint();
                    }
                    Command::ResetAllDbs => {
                        // Stop mint and translator
                        let _ = supervisor.stop_service(ServiceId::EhashMint).await;
                        let _ = supervisor.stop_service(ServiceId::Translator).await;
                        let wallet_result = reset_wallet_db().await;
                        let mint_result = supervisor.reset_mint_db_routed().await;
                        let (success, message) = match (wallet_result, mint_result) {
                            (Ok(w), Ok(m)) => {
                                remove_setup_complete_marker();
                                let _ = event_tx.send(Event::SetupNeeded(true));
                                (true, format!("{} {}", w, m))
                            }
                            (Err(e), Ok(_)) => (false, format!("Wallet reset failed: {}", e)),
                            (Ok(_), Err(e)) => (false, format!("Mint reset failed: {}", e)),
                            (Err(e1), Err(e2)) => (false, format!("Both failed: {}; {}", e1, e2)),
                        };
                        let _ = event_tx.send(Event::DbResetResult { success, message });
                        ctx.request_repaint();
                    }
                    Command::WriteUnitsAndLaunch {
                        role,
                        operator_config,
                        jdc_config,
                        translator_config,
                        translator_binary,
                        tunnel_binary,
                        remote_node_id,
                    } => {
                        // Generate and write unit files
                        let mut all_generated = Vec::new();

                        match role {
                            Role::Operator => {
                                let config = match operator_config {
                                    Some(c) => c,
                                    None => {
                                        let _ = event_tx.send(Event::UnitWriteResult(
                                            Err("No operator config provided".into())
                                        ));
                                        ctx.request_repaint();
                                        continue;
                                    }
                                };
                                all_generated.push(unit_gen::generate_operator_units(&config));

                                if let Some(jdc) = jdc_config {
                                    all_generated.push(unit_gen::generate_jdc_unit(&jdc));
                                }
                            }
                            Role::Miner => {
                                let tunnel_path = match tunnel_binary {
                                    Some(p) => p,
                                    None => {
                                        let _ = event_tx.send(Event::UnitWriteResult(
                                            Err("No tunnel binary path provided".into())
                                        ));
                                        ctx.request_repaint();
                                        continue;
                                    }
                                };
                                all_generated.push(unit_gen::generate_miner_units(
                                    &translator_binary,
                                    &tunnel_path,
                                    &remote_node_id,
                                    translator_config.as_ref(),
                                ));
                            }
                        };

                        // Write all generated units to disk
                        let mut write_failed = false;
                        for generated in &all_generated {
                            if let Err(e) = unit_gen::write_units(generated).await {
                                let _ = event_tx.send(Event::UnitWriteResult(
                                    Err(e.to_string())
                                ));
                                ctx.request_repaint();
                                write_failed = true;
                                break;
                            }
                        }
                        if write_failed {
                            continue;
                        }
                        let _ = event_tx.send(Event::UnitWriteResult(Ok(())));
                        ctx.request_repaint();

                        // Start each service
                        for generated in &all_generated {
                            for unit_config in &generated.units {
                                let unit_name = &unit_config.unit_name;
                                let result = systemd::start(unit_name).await;
                                let success = result.is_ok();
                                let _ = event_tx.send(Event::ServiceLaunchProgress {
                                    service: unit_name.clone(),
                                    success,
                                });
                                ctx.request_repaint();
                            }
                        }

                        // Write marker file to indicate setup is complete
                        write_setup_complete_marker();

                        let _ = event_tx.send(Event::SetupComplete);
                        ctx.request_repaint();
                    }
                }
            }
            _ = death_check.tick() => {
                supervisor.check_health().await;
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
            _ = cookie_tick.tick() => {
                // Periodic remote maintenance on the live session (backoff-gated
                // via ensure_remote, so a cheap no-op when down/in-backoff):
                //  - re-bind any wanted-but-inactive forward (self-heals a
                //    transient bind failure without needing a full mux bounce),
                //  - refresh the remote bitcoind cookie (survives rotation).
                if supervisor.any_remote_data_plane() {
                    if let Some(arc) = supervisor.ensure_remote().await {
                        supervisor.tunnels.establish_all(&arc, &supervisor.config).await;
                        supervisor.refresh_remote_cookie(&arc).await;
                        supervisor.publish_endpoints();
                    }
                }
            }
        }
    }
}

/// Parse the trailing `:port` out of an `http://host:port` URL.
fn parse_port(url: &str) -> Option<u16> {
    url.rsplit(':')
        .next()
        .and_then(|p| p.trim_end_matches('/').parse::<u16>().ok())
}

/// Write the marker file that indicates setup has been completed.
/// Prevents the wizard from showing again on subsequent launches.
fn write_setup_complete_marker() {
    use directories::ProjectDirs;

    let marker_path = if let Some(dirs) = ProjectDirs::from("com", "ehash", "ehash-gui") {
        dirs.config_dir().join("setup_complete")
    } else {
        PathBuf::from(
            std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()),
        )
        .join(".config/ehash-gui/setup_complete")
    };

    if let Some(parent) = marker_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&marker_path, "1");
    info!("Wrote setup complete marker: {}", marker_path.display());
}

/// Check whether the local wallet file exists.
fn wallet_exists() -> bool {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".ehash/wallet.json").exists()
}

/// Remove the setup complete marker so the wizard re-triggers.
fn remove_setup_complete_marker() {
    use directories::ProjectDirs;

    let marker_path = if let Some(dirs) = ProjectDirs::from("com", "ehash", "ehash-gui") {
        dirs.config_dir().join("setup_complete")
    } else {
        PathBuf::from(
            std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()),
        )
        .join(".config/ehash-gui/setup_complete")
    };

    if marker_path.exists() {
        let _ = std::fs::remove_file(&marker_path);
        info!("Removed setup complete marker: {}", marker_path.display());
    }
}

/// Returns true if the setup wizard should be shown.
/// Triggers when BOTH ehash-mint and translator units are either not installed or not active.
/// Returns false if the marker file ~/.config/ehash-gui/setup_complete exists.
pub async fn detect_setup_needed() -> bool {
    use directories::ProjectDirs;

    // Check marker file first — if it exists, setup has already been completed.
    let marker_path = if let Some(dirs) = ProjectDirs::from("com", "ehash", "ehash-gui") {
        dirs.config_dir().join("setup_complete")
    } else {
        PathBuf::from(
            std::env::var("HOME")
                .unwrap_or_else(|_| "/tmp".into()),
        )
        .join(".config/ehash-gui/setup_complete")
    };

    if marker_path.exists() {
        return false;
    }

    // Check unit file states.
    let mint_unit = systemd::unit_file_state("ehash-mint.service").await;
    let translator_unit = systemd::unit_file_state("ehash-translator.service").await;

    // If both units are not found, setup is needed.
    if mint_unit == UnitFileState::NotFound && translator_unit == UnitFileState::NotFound {
        return true;
    }

    // Check if both services are inactive.
    let mint_active = systemd::is_active("ehash-mint.service").await;
    let translator_active = systemd::is_active("ehash-translator.service").await;

    if !mint_active && !translator_active {
        return true;
    }

    false
}

/// Test connectivity to an Iroh remote node by establishing an ephemeral connection.
async fn test_iroh_connection(node_id_str: &str) -> anyhow::Result<()> {
    use anyhow::Context as _;
    use ehash_iroh::IrohClient;
    use ehash_iroh::EndpointId;

    let remote_id: EndpointId = node_id_str.parse()
        .context("invalid node ID format")?;

    let client = IrohClient::new().await
        .context("failed to create Iroh client")?;

    // Attempt to connect with a timeout
    let conn = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        client.connect(remote_id),
    ).await
        .map_err(|_| anyhow::anyhow!("connection timed out after 10s"))?
        .context("Iroh connection failed")?;

    // If we get a connection, the node is reachable. Close cleanly.
    conn.close(ehash_iroh::conn::VarInt::from_u32(0), b"test-complete");

    Ok(())
}

async fn test_tp_sv2_connection(address: &str) -> anyhow::Result<()> {
    use anyhow::Context as _;
    use tokio::net::TcpStream;

    let addr = address.to_string();
    let stream = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        TcpStream::connect(&addr),
    )
    .await
    .map_err(|_| anyhow::anyhow!("connection timed out after 5s"))?
    .context("failed to connect to SV2 template provider")?;

    drop(stream);
    Ok(())
}

async fn test_tp_ipc(network: &str, data_dir: &str) -> anyhow::Result<()> {
    use anyhow::Context as _;
    use std::os::unix::fs::FileTypeExt;

    let base_dir = if data_dir.is_empty() {
        format!(
            "{}/.bitcoin",
            std::env::var("HOME").unwrap_or_else(|_| "/root".to_string())
        )
    } else if data_dir.starts_with("~/") {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/root".to_string());
        format!("{}/{}", home, &data_dir[2..])
    } else {
        data_dir.to_string()
    };

    let socket_path = match network {
        "mainnet" => format!("{}/node.sock", base_dir),
        other => format!("{}/{}/node.sock", base_dir, other),
    };

    let metadata = tokio::fs::metadata(&socket_path)
        .await
        .context(format!("IPC socket not found at {}", socket_path))?;

    if !metadata.file_type().is_socket() && !metadata.file_type().is_fifo() {
        anyhow::bail!("{} exists but is not a socket", socket_path);
    }

    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        tokio::net::UnixStream::connect(&socket_path),
    )
    .await
    .map_err(|_| anyhow::anyhow!("IPC connection timed out after 5s"))?
    .context("failed to connect to Bitcoin Core IPC socket")?;

    Ok(())
}

use crate::channels::BitcoinIpcDiagnosis;

/// Check if an existing bitcoin systemd service supports IPC.
/// Looks for bitcoind.service or bitcoin-node.service and checks
/// whether `bitcoin-node` is available alongside the configured binary.
async fn check_bitcoin_ipc_service(network: &str, data_dir: &str) -> BitcoinIpcDiagnosis {
    // First check if the IPC socket already exists
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    let base_dir = if data_dir.is_empty() {
        format!("{}/.bitcoin", home)
    } else if data_dir.starts_with("~/") {
        format!("{}/{}", home, &data_dir[2..])
    } else {
        data_dir.to_string()
    };
    let socket_path = match network {
        "mainnet" => format!("{}/node.sock", base_dir),
        other => format!("{}/{}/node.sock", base_dir, other),
    };
    if std::path::Path::new(&socket_path).exists() {
        return BitcoinIpcDiagnosis::SocketReady;
    }

    // Try to read the service file
    let service_path = PathBuf::from(&home).join(".config/systemd/user/bitcoind.service");
    let service_content = match tokio::fs::read_to_string(&service_path).await {
        Ok(c) => c,
        Err(_) => {
            // Also try bitcoin-node.service
            let alt_path = PathBuf::from(&home).join(".config/systemd/user/bitcoin-node.service");
            match tokio::fs::read_to_string(&alt_path).await {
                Ok(c) => {
                    // bitcoin-node.service exists but socket not present — might just not be running
                    if c.contains("bitcoin-node") {
                        return BitcoinIpcDiagnosis::SocketReady;
                    }
                    return BitcoinIpcDiagnosis::NoServiceFound;
                }
                Err(_) => return BitcoinIpcDiagnosis::NoServiceFound,
            }
        }
    };

    // Extract ExecStart binary path
    let exec_start_bin = service_content
        .lines()
        .find(|l| l.trim_start().starts_with("ExecStart="))
        .and_then(|l| {
            let after_eq = l.trim_start().strip_prefix("ExecStart=")?;
            // The binary is the first token (may have a backslash continuation)
            after_eq.split_whitespace().next().map(|s| s.to_string())
        });

    let bin_path = match exec_start_bin {
        Some(p) => PathBuf::from(p),
        None => return BitcoinIpcDiagnosis::NotIpcCapable { service_path },
    };

    // Check if bitcoin-node exists alongside the bitcoind binary
    let bin_dir = match bin_path.parent() {
        Some(d) => d,
        None => return BitcoinIpcDiagnosis::NotIpcCapable { service_path },
    };
    let bitcoin_node_bin = bin_dir.join("bitcoin-node");

    if bitcoin_node_bin.exists() {
        BitcoinIpcDiagnosis::NeedsSwitch {
            service_path,
            bitcoin_node_bin,
        }
    } else {
        BitcoinIpcDiagnosis::NotIpcCapable { service_path }
    }
}

/// Rewrite the bitcoind.service to use bitcoin-node instead, enabling IPC.
async fn enable_bitcoin_ipc(service_path: &std::path::Path, bitcoin_node_bin: &std::path::Path) -> Result<()> {
    use anyhow::Context as _;

    let content = tokio::fs::read_to_string(service_path)
        .await
        .context("reading service file")?;

    let mut new_lines = Vec::new();
    let has_ipcbind = content.contains("-ipcbind");
    let mut in_exec_start = false;
    for line in content.lines() {
        if line.trim_start().starts_with("ExecStart=") {
            in_exec_start = true;
            // Replace the bitcoind binary with bitcoin-node
            let old_bin = line
                .trim_start()
                .strip_prefix("ExecStart=")
                .and_then(|l| l.split_whitespace().next())
                .unwrap_or("");
            let new_line = line.replace(old_bin, &bitcoin_node_bin.display().to_string());
            new_lines.push(new_line);
        } else if in_exec_start {
            // We're in a continuation line of ExecStart
            if !line.trim_end().ends_with('\\') {
                // Last continuation line — append -ipcbind=unix here
                if !has_ipcbind {
                    // Turn this last line into a continuation and add ipcbind as the new last
                    new_lines.push(format!("{} \\", line));
                    new_lines.push("    -ipcbind=unix".to_string());
                } else {
                    new_lines.push(line.to_string());
                }
                in_exec_start = false;
            } else {
                new_lines.push(line.to_string());
            }
        } else {
            new_lines.push(line.to_string());
        }
    }

    let new_content = new_lines.join("\n") + "\n";
    tokio::fs::write(service_path, &new_content)
        .await
        .context("writing updated service file")?;

    // Reload systemd to pick up the change
    let output = tokio::process::Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output()
        .await
        .context("running systemctl daemon-reload")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        warn!("daemon-reload stderr: {}", stderr);
    }

    info!("Updated {} to use bitcoin-node for IPC support", service_path.display());
    Ok(())
}

/// Delete the local wallet files (~/.ehash/wallet.json, ~/.ehash/tokens.json).
///
/// The wallet/token store is always LOCAL to the GUI machine (it holds this
/// operator's Cashu proofs), so this is intentionally not remote-routed.
async fn reset_wallet_db() -> Result<String> {
    use anyhow::Context as _;

    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let ehash_dir = PathBuf::from(&home).join(".ehash");

    let mut deleted = Vec::new();

    let wallet_file = ehash_dir.join("wallet.json");
    if wallet_file.exists() {
        tokio::fs::remove_file(&wallet_file).await
            .context("removing wallet.json")?;
        deleted.push("wallet.json");
    }

    let tokens_file = ehash_dir.join("tokens.json");
    if tokens_file.exists() {
        tokio::fs::remove_file(&tokens_file).await
            .context("removing tokens.json")?;
        deleted.push("tokens.json");
    }

    if deleted.is_empty() {
        Ok("Wallet: no files found to delete.".to_string())
    } else {
        info!("Wallet DB reset: deleted {:?}", deleted);
        Ok(format!("Wallet reset: deleted {}.", deleted.join(", ")))
    }
}

/// The mint SQLite DB filenames deleted by a mint reset (relative to the mint
/// data dir `~/.local/share/ehash-mint`).
const MINT_DB_FILES: &[&str] = &["ehash-mint.db", "ehash-mint.db-wal", "ehash-mint.db-shm"];

/// Delete the LOCAL mint SQLite database (~/.local/share/ehash-mint/ehash-mint.db).
async fn reset_mint_db_local() -> Result<String> {
    use anyhow::Context as _;

    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let data_dir = PathBuf::from(&home).join(".local/share/ehash-mint");

    let mut deleted = Vec::new();
    for name in MINT_DB_FILES {
        let f = data_dir.join(name);
        if f.exists() {
            tokio::fs::remove_file(&f).await
                .with_context(|| format!("removing {}", name))?;
            deleted.push(*name);
        }
    }

    if deleted.is_empty() {
        Ok("Mint: no database files found to delete.".to_string())
    } else {
        info!("Mint DB reset (local): deleted {:?}", deleted);
        Ok(format!("Mint reset: deleted {}.", deleted.join(", ")))
    }
}

/// Delete the REMOTE mint SQLite database over the SSH session. Uses a shell so
/// `~` expands on the remote host; `rm -f` is idempotent, and we probe with
/// `ls` first so the success message reflects what was actually present.
async fn reset_mint_db_remote(session: &Session) -> Result<String> {
    // Build a single command that removes each file and reports which existed.
    // `~` expands under the shell; the mint data dir mirrors the local layout.
    let dir = "~/.local/share/ehash-mint";
    let names = MINT_DB_FILES.join(" ");
    // For each file: if it exists print its name, then rm -f it.
    let script = format!(
        "cd {dir} 2>/dev/null || exit 9; deleted=; for f in {names}; do \
         if [ -e \"$f\" ]; then deleted=\"$deleted $f\"; fi; rm -f \"$f\"; done; \
         echo \"DELETED:$deleted\""
    );

    let out = op_timeout(async {
        session.shell(script).output().await.map_err(anyhow::Error::from)
    })
    .await
    .map_err(|()| anyhow::anyhow!("SSH transport failed (remote host unreachable)"))?;

    if !out.status.success() {
        // Exit code 9 = data dir missing; anything else is an unexpected failure.
        let code = out.status.code().unwrap_or(-1);
        if code == 9 {
            return Ok("Mint (remote): data directory not found — nothing to delete.".to_string());
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        anyhow::bail!("remote mint reset failed (exit {code}): {stderr}");
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let deleted: Vec<&str> = stdout
        .lines()
        .find_map(|l| l.strip_prefix("DELETED:"))
        .map(|s| s.split_whitespace().collect())
        .unwrap_or_default();

    if deleted.is_empty() {
        Ok("Mint (remote): no database files found to delete.".to_string())
    } else {
        info!("Mint DB reset (remote): deleted {:?}", deleted);
        Ok(format!("Mint reset (remote): deleted {}.", deleted.join(", ")))
    }
}

/// Restart the bitcoin node service via systemctl --user restart.
/// Tries bitcoind.service first (common name even when binary is bitcoin-node).
async fn restart_bitcoin_node() -> Result<()> {
    use anyhow::Context as _;

    // Try stopping first, then starting — restart can fail if service name changed
    for unit in &["bitcoind.service", "bitcoin-node.service"] {
        let check = tokio::process::Command::new("systemctl")
            .args(["--user", "is-enabled", unit])
            .output()
            .await;
        if let Ok(o) = check {
            if o.status.success() {
                info!("Restarting {}", unit);
                let output = tokio::process::Command::new("systemctl")
                    .args(["--user", "restart", unit])
                    .output()
                    .await
                    .context(format!("failed to restart {}", unit))?;
                if !output.status.success() {
                    let stderr = String::from_utf8_lossy(&output.stderr);
                    anyhow::bail!("systemctl restart {} failed: {}", unit, stderr);
                }
                info!("Restarted {} successfully", unit);
                return Ok(());
            }
        }
    }

    anyhow::bail!("No enabled bitcoin service found (tried bitcoind.service, bitcoin-node.service)")
}
