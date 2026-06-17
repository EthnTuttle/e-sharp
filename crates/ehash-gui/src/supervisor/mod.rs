pub mod credentials;
pub mod health;
pub mod log_tailer;
pub mod monitor;
pub mod process;
pub mod remote_poller;
pub mod restart_policy;
pub mod state_machine;
pub mod sync_gate;
pub mod systemd;

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::Utc;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{error, info, warn};

use eframe::egui;

use crate::channels::{SlotCommand, SlotEvent};
use crate::persistence::config::SlotDefinition;
use crate::persistence::state::{ServiceRuntimeState, SlotRuntimeState};
use crate::persistence::Persistence;
use crate::supervisor::health::{health_check_port, wait_healthy};
use crate::supervisor::log_tailer::{log_tailer_task, TailerCommand};
use crate::supervisor::monitor::{read_process_stats, ProcessStats};
use crate::supervisor::restart_policy::{RestartPolicy, RestartTracker};
use crate::types::{Network, ServiceId, ServiceState, SlotId};

/// Minimal tracking struct for a running service managed by systemd.
/// No Child handle needed — systemd owns the process lifecycle.
struct ActiveService {
    pid: u32,
}

pub struct SlotSupervisor {
    slot: SlotId,
    slot_def: SlotDefinition,
    port_base: u16,
    persistence: std::sync::Arc<Persistence>,
    active_services: HashMap<ServiceId, ActiveService>,
    restart_trackers: HashMap<ServiceId, RestartTracker>,
    event_tx: Sender<SlotEvent>,
    tailer_tx: tokio_mpsc::UnboundedSender<TailerCommand>,
    ctx: egui::Context,
}

impl SlotSupervisor {
    pub fn new(
        slot: SlotId,
        slot_def: SlotDefinition,
        port_base: u16,
        persistence: std::sync::Arc<Persistence>,
        event_tx: Sender<SlotEvent>,
        tailer_tx: tokio_mpsc::UnboundedSender<TailerCommand>,
        ctx: egui::Context,
    ) -> Self {
        let network = slot_def.network;
        let mut restart_trackers = HashMap::new();
        for &service in ServiceId::ALL {
            let policy = service.default_restart_policy(network);
            restart_trackers.insert(service, RestartTracker::new(policy));
        }

        Self {
            slot,
            slot_def,
            port_base,
            persistence,
            active_services: HashMap::new(),
            restart_trackers,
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

    /// Check all services for death via systemd.
    /// For RequireConfirmation services (Restart=no in unit file), emit RestartRequired.
    /// For other services, systemd handles restart automatically (Restart=on-failure),
    /// so we just detect the death and update UI state.
    pub async fn check_deaths(&mut self) {
        let services: Vec<ServiceId> = self.active_services.keys().copied().collect();

        for service in services {
            if !systemd::is_active(self.slot, service).await {
                // Service is no longer active
                self.active_services.remove(&service);
                self.emit_state(service, ServiceState::Failed("Process died".into()));

                if let Some(tracker) = self.restart_trackers.get_mut(&service) {
                    if matches!(tracker.policy, RestartPolicy::RequireConfirmation) {
                        warn!(
                            "{} died — operator confirmation required before restart",
                            service.display_name()
                        );
                        self.send_event(SlotEvent::RestartRequired {
                            slot: self.slot,
                            service,
                            reason: "Process died unexpectedly".into(),
                        });
                    } else {
                        // systemd handles Restart=on-failure automatically.
                        // Check if it came back up after a moment.
                        tokio::time::sleep(Duration::from_secs(3)).await;
                        if systemd::is_active(self.slot, service).await {
                            if let Some(pid) = systemd::main_pid(self.slot, service).await {
                                self.active_services
                                    .insert(service, ActiveService { pid });
                                self.emit_state(service, ServiceState::Running);
                                info!(
                                    "{} restarted automatically by systemd (PID {})",
                                    service.display_name(),
                                    pid
                                );
                            }
                        } else {
                            tracker.record_failure();
                            warn!(
                                "{} died and systemd did not restart it ({} failures)",
                                service.display_name(),
                                tracker.consecutive_failures
                            );
                        }
                    }
                }

                self.save_runtime_state();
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

    /// Resolve the full path to the binary for ExecStart.
    /// Checks PATH, workspace target dirs, and optionally builds via cargo.
    async fn resolve_binary(&mut self, service: ServiceId, cmd: &str) -> Result<String> {
        // First check if the binary is on PATH
        if let Ok(output) = tokio::process::Command::new("which")
            .arg(cmd)
            .output()
            .await
        {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return Ok(path);
            }
        }

        // Check workspace target directories
        if let Some(target_binary) = Self::find_binary_in_target(cmd) {
            info!(
                "{} not on PATH, found in workspace target: {}",
                service.display_name(),
                target_binary.display()
            );
            return Ok(target_binary.to_string_lossy().to_string());
        }

        // Attempt cargo build as last resort
        if service.crate_name().is_some() {
            info!(
                "{} not found, attempting cargo build",
                service.display_name()
            );
            self.emit_state(service, ServiceState::Building);
            match self.cargo_build(service).await {
                Ok(binary_path) => {
                    return Ok(binary_path.to_string_lossy().to_string());
                }
                Err(build_err) => {
                    error!(
                        "Failed to build {}: {}",
                        service.display_name(),
                        build_err
                    );
                    anyhow::bail!(
                        "binary '{}' not found, and build failed: {}",
                        cmd,
                        build_err
                    );
                }
            }
        }

        anyhow::bail!("binary '{}' not found for {}", cmd, service.display_name())
    }

    pub async fn start_service(&mut self, service: ServiceId) -> Result<()> {
        self.emit_state(service, ServiceState::Starting);

        let (cmd, args, mut env) = self.service_command(service);

        // Load credentials from .env file and inject as environment variables.
        if let Some(ref env_file_path) = self.slot_def.env_file {
            match credentials::load_env_file(env_file_path) {
                Ok(file_vars) => {
                    if service == ServiceId::EhashMint {
                        let mapped = credentials::map_rpc_env_vars(&file_vars);
                        env.extend(mapped);
                    }
                    env.extend(file_vars);
                }
                Err(e) => {
                    warn!(
                        "Failed to load env file {}: {}",
                        env_file_path.display(),
                        e
                    );
                }
            }
        }

        // Resolve the full binary path for ExecStart
        let binary_path = match self.resolve_binary(service, &cmd).await {
            Ok(path) => path,
            Err(e) => {
                self.emit_state(service, ServiceState::Failed(e.to_string()));
                return Err(e);
            }
        };

        // Back to Starting state if we went through Building
        self.emit_state(service, ServiceState::Starting);

        // Generate and install the systemd unit file
        let description = format!(
            "ehash slot {} - {}",
            self.slot,
            service.display_name()
        );
        let unit_content = systemd::generate_unit_file(
            self.slot,
            service,
            self.slot_def.network,
            &binary_path,
            &args,
            &env,
            None,
            &description,
        );

        systemd::install_unit(self.slot, service, &unit_content)
            .await
            .with_context(|| format!("failed to install systemd unit for {}", service.display_name()))?;

        // Start the unit
        if let Err(e) = systemd::start(self.slot, service).await {
            self.emit_state(service, ServiceState::Failed(e.to_string()));
            return Err(e);
        }

        // Health check
        if let Some(port) = health_check_port(service, self.port_base) {
            let healthy = wait_healthy(service, port, Duration::from_secs(30)).await;
            if !healthy {
                warn!("{} health check failed", service.display_name());
                self.emit_state(
                    service,
                    ServiceState::Failed("Health check timed out".into()),
                );
                // Stop the unit since it failed health check
                let _ = systemd::stop(self.slot, service).await;
                return Ok(());
            }
        }

        // Get the PID for resource monitoring
        let pid = systemd::main_pid(self.slot, service)
            .await
            .unwrap_or(0);

        // Register with journal tailer
        let _ = self.tailer_tx.send(TailerCommand::Watch {
            service,
            slot_id: self.slot,
        });

        self.active_services.insert(service, ActiveService { pid });
        self.emit_state(service, ServiceState::Running);

        // Record success in restart tracker
        if let Some(tracker) = self.restart_trackers.get_mut(&service) {
            tracker.record_success();
        }
        self.save_runtime_state();
        info!("{} started successfully", service.display_name());

        Ok(())
    }

    pub async fn stop_service(&mut self, service: ServiceId) -> Result<()> {
        self.emit_state(service, ServiceState::Stopping);

        systemd::stop(self.slot, service).await?;
        self.active_services.remove(&service);

        // Unregister log file from tailer
        let _ = self.tailer_tx.send(TailerCommand::Unwatch { service });

        self.emit_state(service, ServiceState::Stopped);
        self.save_runtime_state();
        info!("{} stopped", service.display_name());
        Ok(())
    }

    pub async fn start_all(&mut self) {
        let skip_bitcoind = self.slot_def.bitcoind_rpc_url.is_some();
        let needs_sync_gate = self.slot_def.network != Network::Regtest
            && self.slot_def.env_file.is_some();

        for tier in ServiceId::startup_order() {
            for service in tier {
                if skip_bitcoind && service == ServiceId::Bitcoind {
                    info!(
                        "Skipping local bitcoind for slot {} (external RPC configured)",
                        self.slot
                    );
                    continue;
                }

                // For EhashMint on non-regtest networks, wait for bitcoind sync
                if needs_sync_gate && service == ServiceId::EhashMint {
                    if let Err(e) = self.await_bitcoind_sync().await {
                        self.send_event(SlotEvent::Error {
                            slot: self.slot,
                            msg: format!("Sync gate failed: {}", e),
                        });
                        return;
                    }
                }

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

    /// Wait for bitcoind to complete IBD before allowing mint start.
    async fn await_bitcoind_sync(&self) -> Result<()> {
        let env_file_path = self
            .slot_def
            .env_file
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No env_file configured for sync gate"))?;

        let env_vars = credentials::load_env_file(env_file_path)
            .context("Failed to load .env file for sync gate")?;

        let scheme = env_vars
            .get("BITCOIND_RPC_SCHEME")
            .cloned()
            .unwrap_or_else(|| "http".to_string());
        let host = env_vars
            .get("BITCOIND_RPC_HOST")
            .cloned()
            .unwrap_or_else(|| "127.0.0.1".to_string());
        let port: u16 = env_vars
            .get("BITCOIND_RPC_PORT")
            .and_then(|p| p.parse().ok())
            .unwrap_or(8332);
        let user = env_vars
            .get("BITCOIND_RPC_USER")
            .cloned()
            .unwrap_or_else(|| "bitcoin".to_string());
        let password = env_vars
            .get("BITCOIND_RPC_PASSWORD")
            .cloned()
            .unwrap_or_default();

        let slot = self.slot;
        let event_tx = self.event_tx.clone();
        let ctx = self.ctx.clone();

        sync_gate::wait_for_sync(
            &scheme,
            &host,
            port,
            &user,
            &password,
            Duration::from_secs(10),
            |status| {
                let _ = event_tx.send(SlotEvent::SyncProgress {
                    slot,
                    progress: status.progress,
                    blocks: status.blocks,
                    headers: status.headers,
                    synced: status.synced,
                });
                ctx.request_repaint();
            },
        )
        .await
    }

    pub async fn stop_all(&mut self) {
        let order = ServiceId::startup_order();
        for tier in order.into_iter().rev() {
            for service in tier {
                if self.active_services.contains_key(&service) {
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

    /// Recover services that are already running as systemd units from a previous session.
    /// Queries systemd for active ehash-* units and re-registers them in the active_services map.
    pub async fn recover_from_systemd(&mut self) {
        for &service in ServiceId::ALL {
            if systemd::is_active(self.slot, service).await {
                if let Some(pid) = systemd::main_pid(self.slot, service).await {
                    self.active_services
                        .insert(service, ActiveService { pid });
                    self.emit_state(service, ServiceState::Running);

                    // Register with journal tailer
                    let _ = self.tailer_tx.send(TailerCommand::Watch {
                        service,
                        slot_id: self.slot,
                    });

                    info!(
                        "Recovered {} from systemd (PID {})",
                        service.display_name(),
                        pid
                    );
                }
            }
        }
    }

    /// Build a RuntimeState from the current active services and save it to disk.
    fn save_runtime_state(&self) {
        let data_dir = self.persistence.slot_data_dir(self.slot);

        let mut services = HashMap::new();
        for (service_id, active) in &self.active_services {
            let port = health_check_port(*service_id, self.port_base);
            let unit = systemd::unit_name(self.slot, *service_id);
            services.insert(
                *service_id,
                ServiceRuntimeState {
                    pid: active.pid,
                    port,
                    state: ServiceState::Running,
                    log_file: std::path::PathBuf::from(format!("journal:{}", unit)),
                    started_at: Some(Utc::now()),
                    log_offset: 0,
                },
            );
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

    /// Save the final runtime state on shutdown (systemd units persist independently).
    pub fn save_shutdown_state(&self) {
        let data_dir = self.persistence.slot_data_dir(self.slot);

        let mut services = HashMap::new();
        for (service_id, active) in &self.active_services {
            let port = health_check_port(*service_id, self.port_base);
            let unit = systemd::unit_name(self.slot, *service_id);
            services.insert(
                *service_id,
                ServiceRuntimeState {
                    pid: active.pid,
                    port,
                    state: ServiceState::Running,
                    log_file: std::path::PathBuf::from(format!("journal:{}", unit)),
                    started_at: Some(Utc::now()),
                    log_offset: 0,
                },
            );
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

    fn generate_mint_config(&self, base: u16, mint_data_dir: &std::path::Path) -> String {
        let network = self.slot_def.network;
        let ldk_network = match network {
            crate::types::Network::Mainnet => "bitcoin",
            crate::types::Network::Testnet => "testnet",
            crate::types::Network::Signet => "signet",
            crate::types::Network::Regtest => "regtest",
        };

        // For regtest with no external RPC, inline the credentials
        // For mainnet with env_file, use placeholders (overridden by env vars at spawn)
        let rpc_section = if self.slot_def.env_file.is_some() {
            // Credentials come from env vars (EHASH_MINT__BITCOIN_RPC__*)
            "[bitcoin_rpc]\nhost = \"127.0.0.1\"\nport = 8332\nscheme = \"http\"\nuser = \"placeholder\"\npassword = \"placeholder\"\n".to_string()
        } else {
            format!(
                "[bitcoin_rpc]\nhost = \"127.0.0.1\"\nport = {}\nscheme = \"http\"\nuser = \"bitcoin\"\npassword = \"bitcoin\"\n",
                base
            )
        };

        // Sv2 keys: placeholders overridden by env vars for mainnet,
        // dev keys for regtest
        let (pub_key, sec_key) = if network == crate::types::Network::Regtest {
            (
                "9a6e5a6e5a6e5a6e5a6e5a6e5a6e5a6e5a6e5a6e5a6e5a6e5a6e5a6e5a6e5a6e".to_string(),
                "1b7e1b7e1b7e1b7e1b7e1b7e1b7e1b7e1b7e1b7e1b7e1b7e1b7e1b7e1b7e1b7e".to_string(),
            )
        } else {
            // Overridden by EHASH_MINT__SV2__AUTHORITY_PUBLIC_KEY etc.
            (
                "0000000000000000000000000000000000000000000000000000000000000000".to_string(),
                "0000000000000000000000000000000000000000000000000000000000000000".to_string(),
            )
        };

        format!(
            r#"[sv2]
listen_host = "0.0.0.0"
listen_port = {}
authority_public_key = "{}"
authority_secret_key = "{}"

[mint]
listen_host = "127.0.0.1"
listen_port = {}
name = "ehash Mint"
description = "Mining share ecash"
base_reward = 1000000
block_bonus_multiplier = 100
quote_expiry_secs = 86400

[database]
type = "sqlite"
path = "{}"

{}

[ldk]
enabled = {}
network = "{}"
storage_dir = "{}"
listen_host = "0.0.0.0"
listen_port = {}
web_port = {}
fee_percent = 0.0
min_fee = 0

[logging]
level = "info"
format = "text"
"#,
            base + 9,
            pub_key,
            sec_key,
            base + 10,
            mint_data_dir.join("ehash-mint.db").display(),
            rpc_section,
            network != crate::types::Network::Regtest,
            ldk_network,
            mint_data_dir.join("ldk-data").display(),
            base + 11,
            base + 12,
        )
    }

    fn service_command(&self, service: ServiceId) -> (String, Vec<String>, HashMap<String, String>) {
        let base = self.port_base;
        let data_dir = self.persistence.slot_data_dir(self.slot);
        let network = self.slot_def.network;
        let external_rpc = self.slot_def.bitcoind_rpc_url.as_deref();

        match service {
            ServiceId::Bitcoind => {
                let mut args = Vec::new();
                if let Some(flag) = network.bitcoind_flag() {
                    args.push(flag.to_string());
                }
                args.extend([
                    format!("-datadir={}", data_dir.join("bitcoind").display()),
                    format!("-rpcport={}", base),
                    format!("-port={}", base + 1),
                    format!("-zmqpubrawblock=tcp://127.0.0.1:{}", base + 3),
                    format!("-zmqpubrawtx=tcp://127.0.0.1:{}", base + 4),
                    "-rpcuser=bitcoin".to_string(),
                    "-rpcpassword=bitcoin".to_string(),
                    "-fallbackfee=0.00001".to_string(),
                    "-txindex=1".to_string(),
                ]);
                ("bitcoin-node".to_string(), args, HashMap::new())
            }
            ServiceId::EhashMint => {
                let mint_data_dir = data_dir.join("mint");
                let config_path = mint_data_dir.join("config.toml");

                // Generate a config file for this slot
                let _ = std::fs::create_dir_all(&mint_data_dir);
                let config_content = self.generate_mint_config(base, &mint_data_dir);
                let _ = std::fs::write(&config_path, config_content);

                (
                    "ehash-mint".to_string(),
                    vec![
                        "--config".to_string(),
                        config_path.display().to_string(),
                    ],
                    HashMap::new(),
                )
            }
            ServiceId::Mujina => (
                "mujina-minerd".to_string(),
                vec![
                    "--url".to_string(),
                    format!("127.0.0.1:{}", base + 8),
                    "--threads".to_string(),
                    "2".to_string(),
                ],
                HashMap::new(),
            ),
            ServiceId::Pool => (
                "pool_sv2".to_string(),
                vec![
                    "--port".to_string(),
                    (base + 5).to_string(),
                ],
                HashMap::new(),
            ),
            ServiceId::Jds => (
                "jd_server".to_string(),
                vec![
                    "--port".to_string(),
                    (base + 6).to_string(),
                ],
                HashMap::new(),
            ),
            ServiceId::Jdc => (
                "ehash-jdc".to_string(),
                vec![
                    "--port".to_string(),
                    (base + 7).to_string(),
                ],
                HashMap::new(),
            ),
            ServiceId::Translator => (
                "ehash-translator".to_string(),
                vec![
                    "--port".to_string(),
                    (base + 8).to_string(),
                ],
                HashMap::new(),
            ),
            ServiceId::Lnd => {
                let rpc_host = if let Some(url) = external_rpc {
                    // Extract host:port from external URL (strip scheme and path)
                    url.trim_start_matches("http://")
                        .trim_start_matches("https://")
                        .split('@')
                        .last()
                        .unwrap_or(&format!("127.0.0.1:{}", base))
                        .split('/')
                        .next()
                        .unwrap_or(&format!("127.0.0.1:{}", base))
                        .to_string()
                } else {
                    format!("127.0.0.1:{}", base)
                };
                (
                    "lnd".to_string(),
                    vec![
                        network.lnd_flag().to_string(),
                        format!("--listen=127.0.0.1:{}", base + 13),
                        format!("--rpclisten=127.0.0.1:{}", base + 14),
                        format!("--restlisten=127.0.0.1:{}", base + 15),
                        format!("--lnddir={}", data_dir.join("lnd").display()),
                        "--bitcoin.node=bitcoind".to_string(),
                        format!("--bitcoind.rpchost={}", rpc_host),
                        "--bitcoind.rpcuser=bitcoin".to_string(),
                        "--bitcoind.rpcpass=bitcoin".to_string(),
                        format!("--bitcoind.zmqpubrawblock=tcp://127.0.0.1:{}", base + 3),
                        format!("--bitcoind.zmqpubrawtx=tcp://127.0.0.1:{}", base + 4),
                    ],
                    HashMap::new(),
                )
            }
            ServiceId::Cln => (
                "lightningd".to_string(),
                vec![
                    format!("--network={}", network.cln_network()),
                    format!("--addr=127.0.0.1:{}", base + 16),
                    format!("--lightning-dir={}", data_dir.join("cln").display()),
                    format!("--bitcoin-rpcport={}", base),
                    "--bitcoin-rpcuser=bitcoin".to_string(),
                    "--bitcoin-rpcpassword=bitcoin".to_string(),
                ],
                HashMap::new(),
            ),
            ServiceId::IrohTunnel => {
                let remote = self.slot_def.iroh_remote_node_id.clone()
                    .unwrap_or_else(|| "UNCONFIGURED".to_string());
                let config_dir = data_dir.join("iroh");
                let _ = std::fs::create_dir_all(&config_dir);
                (
                    "iroh-tunnel".to_string(),
                    vec![
                        "--remote".to_string(),
                        remote,
                        "--listen-port".to_string(),
                        (base + 2).to_string(),
                        "--config-dir".to_string(),
                        config_dir.display().to_string(),
                    ],
                    HashMap::new(),
                )
            }
        }
    }

    /// Locate the workspace root by walking up from the current exe or using CARGO_MANIFEST_DIR.
    fn workspace_root() -> Option<std::path::PathBuf> {
        std::env::current_exe()
            .ok()
            .and_then(|p| {
                // Walk up from the binary to find Cargo.toml
                let mut dir = p.parent()?.to_path_buf();
                loop {
                    if dir.join("Cargo.toml").exists() {
                        let content = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
                        if content.contains("[workspace]") {
                            return Some(dir);
                        }
                    }
                    if !dir.pop() {
                        return None;
                    }
                }
            })
            .or_else(|| {
                // Fallback: check CARGO_MANIFEST_DIR at compile time
                let manifest = env!("CARGO_MANIFEST_DIR");
                let path = std::path::Path::new(manifest);
                path.parent()?.parent().map(|p| p.to_path_buf())
            })
    }

    /// Search for a binary in the workspace target/release/ and target/debug/ directories.
    /// Returns the path to the binary if found.
    fn find_binary_in_target(binary_name: &str) -> Option<std::path::PathBuf> {
        let workspace_dir = Self::workspace_root()?;

        // Check target/release/ first (preferred: optimized build)
        let release_path = workspace_dir.join("target").join("release").join(binary_name);
        if release_path.is_file() {
            info!("Found {} in target/release/", binary_name);
            return Some(release_path);
        }

        // Check target/debug/ as fallback
        let debug_path = workspace_dir.join("target").join("debug").join(binary_name);
        if debug_path.is_file() {
            info!("Found {} in target/debug/", binary_name);
            return Some(debug_path);
        }

        None
    }

    async fn cargo_build(&self, service: ServiceId) -> Result<std::path::PathBuf> {
        let crate_name = service
            .crate_name()
            .ok_or_else(|| anyhow::anyhow!("no crate mapping for {}", service.name()))?;

        let workspace_dir = Self::workspace_root()
            .ok_or_else(|| anyhow::anyhow!("cannot locate workspace root"))?;

        info!("Building {} from workspace at {}", crate_name, workspace_dir.display());

        let output = tokio::process::Command::new("cargo")
            .args(["build", "--package", crate_name])
            .current_dir(&workspace_dir)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .await
            .with_context(|| format!("failed to run cargo build for {crate_name}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("cargo build failed for {crate_name}:\n{stderr}");
        }

        let binary_path = workspace_dir.join("target").join("debug").join(service.name());
        if !binary_path.exists() {
            anyhow::bail!(
                "cargo build succeeded but binary not found at {}",
                binary_path.display()
            );
        }

        info!("Built {} successfully", service.display_name());
        Ok(binary_path)
    }
}

pub async fn supervisor_task(
    slot: SlotId,
    slot_def: SlotDefinition,
    port_base: u16,
    persistence: std::sync::Arc<Persistence>,
    event_tx: Sender<SlotEvent>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<SlotCommand>,
    ctx: egui::Context,
    _recovered_services: Option<HashMap<ServiceId, ServiceRuntimeState>>,
) {
    // Spawn the log tailer as a sibling task
    let (tailer_tx, tailer_rx) = tokio_mpsc::unbounded_channel::<TailerCommand>();
    let tailer_event_tx = event_tx.clone();
    let tailer_ctx = ctx.clone();
    tokio::spawn(log_tailer_task(slot, tailer_event_tx, tailer_rx, tailer_ctx));

    let mut supervisor =
        SlotSupervisor::new(slot, slot_def, port_base, persistence, event_tx.clone(), tailer_tx, ctx.clone());

    // Instead of adopting processes by PID, query systemd for active units
    supervisor.recover_from_systemd().await;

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
                supervisor.check_deaths().await;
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
                if !supervisor.active_services.is_empty() {
                    ctx.request_repaint();
                }
            }
        }
    }
}
