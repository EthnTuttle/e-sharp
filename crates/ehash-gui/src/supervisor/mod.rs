pub mod credentials;
pub mod health;
pub mod log_tailer;
pub mod monitor;
pub mod process;
pub mod restart_policy;
pub mod state_machine;
pub mod sync_gate;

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
use crate::supervisor::process::ProcessController;
use crate::supervisor::restart_policy::{RestartPolicy, RestartTracker};
use crate::types::{Network, ServiceId, ServiceState, SlotId};

pub struct SlotSupervisor {
    slot: SlotId,
    slot_def: SlotDefinition,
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
            processes: HashMap::new(),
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

        let (cmd, args, mut env) = self.service_command(service);

        // Load credentials from .env file and inject as environment variables.
        // For EhashMint, map BITCOIND_RPC_* to EHASH_MINT__BITCOIN_RPC__* vars.
        // All other vars from the file are passed through as-is (covers
        // EHASH_MINT__SV2__AUTHORITY_SECRET_KEY, EHASH_MINT__MINT__MINT_SEED, etc.).
        if let Some(ref env_file_path) = self.slot_def.env_file {
            match credentials::load_env_file(env_file_path) {
                Ok(file_vars) => {
                    if service == ServiceId::EhashMint {
                        // Map BITCOIND_RPC_* -> EHASH_MINT__BITCOIN_RPC__* for the mint
                        let mapped = credentials::map_rpc_env_vars(&file_vars);
                        env.extend(mapped);
                    }
                    // Pass all vars from the .env file through (covers secrets, seeds, keys)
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

        let spawn_result =
            ProcessController::spawn(service, &cmd, &args, &env, None, log_file.clone()).await;

        let spawn_result = match spawn_result {
            Ok(controller) => Ok(controller),
            Err(e) => {
                // PATH lookup failed — check workspace target directories
                let target_result = if let Some(target_binary) = Self::find_binary_in_target(&cmd) {
                    info!(
                        "{} not on PATH, found in workspace target: {}",
                        service.display_name(),
                        target_binary.display()
                    );
                    ProcessController::spawn(
                        service,
                        target_binary.to_str().unwrap(),
                        &args,
                        &env,
                        None,
                        log_file.clone(),
                    )
                    .await
                    .ok()
                } else {
                    None
                };

                if let Some(controller) = target_result {
                    Ok(controller)
                } else if service.crate_name().is_some() {
                    // Not in target/ either — attempt cargo build
                    info!(
                        "{} not found, attempting cargo build",
                        service.display_name()
                    );
                    self.emit_state(service, ServiceState::Building);
                    match self.cargo_build(service).await {
                        Ok(binary_path) => {
                            self.emit_state(service, ServiceState::Starting);
                            ProcessController::spawn(
                                service,
                                binary_path.to_str().unwrap(),
                                &args,
                                &env,
                                None,
                                log_file.clone(),
                            )
                            .await
                        }
                        Err(build_err) => {
                            error!(
                                "Failed to build {}: {}",
                                service.display_name(),
                                build_err
                            );
                            Err(e.context(format!(
                                "binary not found, and build failed: {build_err}"
                            )))
                        }
                    }
                } else {
                    Err(e)
                }
            }
        };

        match spawn_result {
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
            let grace = service.stop_grace_period(self.slot_def.network);
            controller.stop(grace).await?;
        }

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
    recovered_services: Option<HashMap<ServiceId, ServiceRuntimeState>>,
) {
    // Spawn the log tailer as a sibling task
    let (tailer_tx, tailer_rx) = tokio_mpsc::unbounded_channel::<TailerCommand>();
    let tailer_event_tx = event_tx.clone();
    let tailer_ctx = ctx.clone();
    tokio::spawn(log_tailer_task(slot, tailer_event_tx, tailer_rx, tailer_ctx));

    let mut supervisor =
        SlotSupervisor::new(slot, slot_def, port_base, persistence, event_tx.clone(), tailer_tx, ctx.clone());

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
