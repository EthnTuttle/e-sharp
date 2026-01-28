//! Development environment orchestrator.

use std::time::Duration;

use ehash_cli::Wallet;
use tracing::{error, info};

use crate::config::DevConfig;
use crate::process::ProcessManager;
use crate::services::{
    Service,
    bitcoind::{BitcoindService, generate_blocks},
    ehash_mint::EhashMintService,
    jdc::JdcService,
    jds::JdsService,
    pool::PoolService,
    translator::TranslatorService,
};
use crate::wallet::init_or_load_wallet;

/// Default timeout for services to become ready.
const DEFAULT_READY_TIMEOUT: Duration = Duration::from_secs(60);

/// Development environment managing all services.
pub struct DevEnvironment {
    config: DevConfig,
    manager: ProcessManager,
    /// The wallet for this development environment.
    wallet: Option<Wallet>,
}

impl DevEnvironment {
    /// Creates a new development environment.
    pub fn new(config: DevConfig) -> Self {
        let manager = ProcessManager::new(config.logs_dir());
        Self {
            config,
            manager,
            wallet: None,
        }
    }

    /// Returns the wallet's hpub if initialized.
    pub fn wallet_hpub(&self) -> Option<String> {
        self.wallet.as_ref().map(|w| w.public_key_hpub())
    }

    /// Starts all services in the correct order.
    pub async fn start(&mut self) -> anyhow::Result<()> {
        info!("Starting ehash development environment...");
        info!("Data directory: {}", self.config.data_dir.display());

        // Allocate dynamic ports to avoid conflicts
        self.config.allocate_ports()?;

        // Ensure data directory exists
        tokio::fs::create_dir_all(&self.config.data_dir).await?;

        // Initialize or load wallet (deterministic based on data_dir)
        let wallet = init_or_load_wallet(&self.config.data_dir)?;
        let wallet_hpub = wallet.public_key_hpub();
        self.wallet = Some(wallet);
        info!("Wallet hpub: {}", wallet_hpub);

        // Create symlink for easy log access (.ehash-dev -> /tmp/ehash-dev-xxx)
        if let Err(e) = self.config.create_symlink() {
            // Non-fatal - symlink is a convenience feature
            tracing::warn!("Could not create symlink: {}", e);
        }

        // 1. Start bitcoind
        let bitcoind = BitcoindService::new(
            self.config.bitcoind.clone(),
            self.config.bitcoind_data_dir(),
        );
        self.start_service(&bitcoind).await?;

        // Generate initial blocks (101 for maturity)
        info!("Generating initial blocks...");
        generate_blocks(&self.config.bitcoind, &self.config.bitcoind_data_dir(), 101).await?;

        // 2. Start pool (connects to bitcoin-node via IPC)
        let pool = PoolService::new(
            self.config.pool.clone(),
            self.config.data_dir.clone(),
            self.config.bitcoind_data_dir(),
        );
        self.start_service(&pool).await?;

        // 3. Start JDS
        let jds = JdsService::new(
            self.config.jds.clone(),
            self.config.bitcoind.clone(),
            self.config.data_dir.clone(),
        );
        self.start_service(&jds).await?;

        // 4. Start ehash-jdc (connects to bitcoin-node via IPC)
        let mut jdc = JdcService::new(
            self.config.jdc.clone(),
            self.config.data_dir.clone(),
            self.config.pool.port,
            self.config.jds.port,
            self.config.bitcoind_data_dir(),
        );

        // 5. Start ehash-mint (receives share reports from JDC)
        if self.config.ehash_mint.enabled {
            let mint = EhashMintService::new(
                self.config.ehash_mint.clone(),
                self.config.data_dir.clone(),
            );
            self.start_service(&mint).await?;

            // Configure JDC to connect to mint
            jdc = jdc.with_mint(self.config.ehash_mint.sv2_port);
        }

        self.start_service(&jdc).await?;

        // 6. Start ehash-translator
        let translator = TranslatorService::new(
            self.config.translator.clone(),
            self.config.data_dir.clone(),
            self.config.jdc.port, // Connect translator to JDC
        );
        self.start_service(&translator).await?;

        // Note: mujina is started separately via mprocs for interactive control

        info!("All services started successfully!");
        self.print_status();

        Ok(())
    }

    /// Starts a single service and waits for it to be ready.
    async fn start_service(&mut self, service: &dyn Service) -> anyhow::Result<()> {
        info!("Starting {}...", service.name());

        service.start(&mut self.manager).await?;

        info!("Waiting for {} to be ready...", service.name());
        match service.wait_ready(DEFAULT_READY_TIMEOUT).await {
            Ok(()) => {
                info!("{} is ready", service.name());
                Ok(())
            }
            Err(e) => {
                error!("{} failed to become ready: {}", service.name(), e);
                Err(e)
            }
        }
    }

    /// Stops all services.
    pub async fn stop(&mut self) -> anyhow::Result<()> {
        info!("Stopping ehash development environment...");
        self.manager.stop_all().await?;
        info!("All services stopped");
        Ok(())
    }

    /// Returns the process manager for direct access.
    pub fn manager(&self) -> &ProcessManager {
        &self.manager
    }

    /// Returns a mutable reference to the process manager.
    pub fn manager_mut(&mut self) -> &mut ProcessManager {
        &mut self.manager
    }

    /// Prints the status of all services.
    pub fn print_status(&mut self) {
        println!("\n=== ehash-dev Status ===\n");

        println!("Data directory:     {}", self.config.data_dir.display());
        println!(
            "Symlink:            {} -> data dir",
            self.config.link_dir.display()
        );
        println!(
            "Logs:               {}/logs/",
            self.config.link_dir.display()
        );

        // Show wallet info
        if let Some(hpub) = self.wallet_hpub() {
            println!();
            println!("Wallet hpub:        {}", hpub);
            println!(
                "Wallet file:        {}/wallet.json",
                self.config.link_dir.display()
            );
        }
        println!();

        for name in self.manager.names().to_vec() {
            let running = self.manager.is_running(&name);
            let status = if running { "RUNNING" } else { "STOPPED" };
            // Show relative path via symlink for convenience
            let log_path = format!("{}/logs/{}.log", self.config.link_dir.display(), name);

            println!("{:20} {:10} {}", name, status, log_path);
        }

        println!("\n=== Ports ===\n");
        println!(
            "Bitcoin RPC:        127.0.0.1:{}",
            self.config.bitcoind.rpc_port
        );
        println!(
            "Bitcoin P2P:        127.0.0.1:{}",
            self.config.bitcoind.p2p_port
        );
        println!(
            "Bitcoin ZMQ Block:  127.0.0.1:{}",
            self.config.bitcoind.zmq_block_port
        );
        println!(
            "Bitcoin ZMQ Tx:     127.0.0.1:{}",
            self.config.bitcoind.zmq_tx_port
        );
        println!("Pool:               127.0.0.1:{}", self.config.pool.port);
        println!("JDS:                127.0.0.1:{}", self.config.jds.port);
        println!("ehash-jdc:          127.0.0.1:{}", self.config.jdc.port);
        println!(
            "ehash-translator:   127.0.0.1:{} (SV1)",
            self.config.translator.port
        );
        if self.config.ehash_mint.enabled {
            println!(
                "ehash-mint (Sv2):   127.0.0.1:{}",
                self.config.ehash_mint.sv2_port
            );
            println!(
                "ehash-mint (HTTP):  127.0.0.1:{}",
                self.config.ehash_mint.http_port
            );
        }
        println!("\n=== IPC Socket ===\n");
        println!(
            "Bitcoin Node IPC:   {}",
            self.config
                .bitcoind_data_dir()
                .join("regtest/node.sock")
                .display()
        );

        // Print CLI hints
        if self.config.ehash_mint.enabled {
            println!("\n=== CLI Usage ===\n");
            println!(
                "Query quotes:  ehash-cli --wallet-path {}/wallet.json quotes list --mint http://127.0.0.1:{}",
                self.config.link_dir.display(),
                self.config.ehash_mint.http_port
            );
            println!(
                "Show wallet:   ehash-cli --wallet-path {}/wallet.json wallet show",
                self.config.link_dir.display()
            );
        }
        println!();
    }

    /// Generates additional blocks.
    pub async fn generate_blocks(&self, count: u32) -> anyhow::Result<()> {
        generate_blocks(
            &self.config.bitcoind,
            &self.config.bitcoind_data_dir(),
            count,
        )
        .await
    }

    /// Returns the config.
    pub fn config(&self) -> &DevConfig {
        &self.config
    }
}

impl Drop for DevEnvironment {
    fn drop(&mut self) {
        // ProcessManager's drop will handle killing processes
    }
}
