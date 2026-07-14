pub mod discovery;
pub mod log_tailer;
pub mod metrics_poller;
pub mod monitor;
pub mod rpc_check;
pub mod ssh;
pub mod systemd;
pub mod unit_gen;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

use anyhow::Result;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{error, info, warn};

use eframe::egui;

use crate::channels::{Command, Event};
use crate::persistence::config::AppConfig;
use crate::supervisor::log_tailer::{log_tailer_task, TailerCommand};
use crate::supervisor::metrics_poller::{metrics_poller_task, PollerConfig};
use crate::supervisor::monitor::{read_process_stats, ProcessStats};
use crate::supervisor::systemd::UnitFileState;
use crate::types::{ServiceId, ServiceState};
use crate::ui::setup_wizard::Role;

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

    /// Detect services that are already running (or failing) as systemd units.
    /// Called at startup to re-discover state without requiring persistence.
    pub async fn detect_running(&mut self) {
        for &service in ServiceId::ALL {
            if !self.config.is_enabled(service) {
                continue;
            }

            let unit = self.config.unit_name(service);
            let state = systemd::active_state(&unit).await;

            match state.as_deref() {
                Some("active") => {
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
                Some("failed") | Some("activating") => {
                    self.emit_state(
                        service,
                        ServiceState::Failed("service failed — check logs".into()),
                    );

                    let _ = self.tailer_tx.send(TailerCommand::Watch {
                        service,
                        unit_name: unit.clone(),
                    });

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

    /// Check all enabled services for state changes (deaths and recoveries).
    pub async fn check_health(&mut self) {
        for &service in ServiceId::ALL {
            if !self.config.is_enabled(service) {
                continue;
            }

            let unit = self.config.unit_name(service);
            let is_tracked = self.active_services.contains_key(&service);

            if is_tracked {
                // Check for unexpected death
                if !systemd::is_active(&unit).await {
                    self.active_services.remove(&service);
                    self.emit_state(service, ServiceState::Failed("Process died".into()));
                    warn!("{} is no longer active", service.display_name());
                    let _ = self.tailer_tx.send(TailerCommand::Unwatch { service });
                }
            } else {
                // Check for recovery (service came up since last check)
                if systemd::is_active(&unit).await {
                    if let Some(pid) = systemd::main_pid(&unit).await {
                        self.active_services.insert(service, ActiveService { pid });
                        self.emit_state(service, ServiceState::Running);
                        let _ = self.tailer_tx.send(TailerCommand::Watch {
                            service,
                            unit_name: unit.clone(),
                        });
                        info!("{} recovered (PID {})", service.display_name(), pid);
                    }
                }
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

    // Spawn the structured metrics poller as a sibling task.
    let poller_config = PollerConfig::from_env(
        config.env_file.as_deref(),
        config.mint_url.as_deref(),
    );
    let poller_event_tx = event_tx.clone();
    let poller_ctx = ctx.clone();
    tokio::spawn(metrics_poller_task(poller_config, poller_event_tx, poller_ctx));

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
                    Command::SaveShutdownState => {
                        // Not handled by supervisor.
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
                        let result = reset_mint_db().await;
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
                        let mint_result = reset_mint_db().await;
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
        }
    }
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

/// Delete the mint SQLite database (~/.local/share/ehash-mint/ehash-mint.db).
async fn reset_mint_db() -> Result<String> {
    use anyhow::Context as _;

    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let data_dir = PathBuf::from(&home).join(".local/share/ehash-mint");

    let mut deleted = Vec::new();

    // The main DB file
    let db_file = data_dir.join("ehash-mint.db");
    if db_file.exists() {
        tokio::fs::remove_file(&db_file).await
            .context("removing ehash-mint.db")?;
        deleted.push("ehash-mint.db");
    }

    // SQLite WAL and SHM companion files
    let wal_file = data_dir.join("ehash-mint.db-wal");
    if wal_file.exists() {
        tokio::fs::remove_file(&wal_file).await
            .context("removing ehash-mint.db-wal")?;
        deleted.push("ehash-mint.db-wal");
    }
    let shm_file = data_dir.join("ehash-mint.db-shm");
    if shm_file.exists() {
        tokio::fs::remove_file(&shm_file).await
            .context("removing ehash-mint.db-shm")?;
        deleted.push("ehash-mint.db-shm");
    }

    if deleted.is_empty() {
        Ok("Mint: no database files found to delete.".to_string())
    } else {
        info!("Mint DB reset: deleted {:?}", deleted);
        Ok(format!("Mint reset: deleted {}.", deleted.join(", ")))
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
