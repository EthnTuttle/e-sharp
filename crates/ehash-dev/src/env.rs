//! Development environment orchestrator.

use std::time::Duration;

use ehash_cli::Wallet;
use tracing::{error, info};

use crate::config::DevConfig;
use crate::process::ProcessManager;
use crate::services::{
    Service,
    bitcoind::{BitcoindService, generate_blocks},
    cln::ClnService,
    ehash_mint::EhashMintService,
    jdc::JdcService,
    jds::JdsService,
    lnd::LndService,
    pool::PoolService,
    translator::TranslatorService,
};
use crate::wallet::{init_or_load_wallet, init_or_load_wallet2};

/// Default timeout for services to become ready.
const DEFAULT_READY_TIMEOUT: Duration = Duration::from_secs(60);

/// Development environment managing all services.
pub struct DevEnvironment {
    config: DevConfig,
    manager: ProcessManager,
    /// The primary wallet for this development environment.
    wallet: Option<Wallet>,
    /// The second wallet for testing transfers.
    wallet2: Option<Wallet>,
    /// LND service reference for Lightning operations.
    lnd_service: Option<LndService>,
    /// CLN service reference for BOLT12 operations.
    cln_service: Option<ClnService>,
}

impl DevEnvironment {
    /// Creates a new development environment.
    pub fn new(config: DevConfig) -> Self {
        let manager = ProcessManager::new(config.logs_dir());
        Self {
            config,
            manager,
            wallet: None,
            wallet2: None,
            lnd_service: None,
            cln_service: None,
        }
    }

    /// Returns the wallet's hpub if initialized.
    pub fn wallet_hpub(&self) -> Option<String> {
        self.wallet.as_ref().map(|w| w.public_key_hpub())
    }

    /// Returns the second wallet's hpub if initialized.
    pub fn wallet2_hpub(&self) -> Option<String> {
        self.wallet2.as_ref().map(|w| w.public_key_hpub())
    }

    /// Starts all services in the correct order.
    pub async fn start(&mut self) -> anyhow::Result<()> {
        info!("Starting ehash development environment...");
        info!("Data directory: {}", self.config.data_dir.display());

        // Allocate dynamic ports to avoid conflicts
        self.config.allocate_ports()?;

        // Ensure data directory exists
        tokio::fs::create_dir_all(&self.config.data_dir).await?;

        // Initialize or load wallets (deterministic based on data_dir)
        let wallet = init_or_load_wallet(&self.config.data_dir)?;
        let wallet_hpub = wallet.public_key_hpub();
        self.wallet = Some(wallet);
        info!("Wallet 1 hpub: {}", wallet_hpub);

        let wallet2 = init_or_load_wallet2(&self.config.data_dir)?;
        let wallet2_hpub = wallet2.public_key_hpub();
        self.wallet2 = Some(wallet2);
        info!("Wallet 2 hpub: {}", wallet2_hpub);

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

        // 2. Start LND (Lightning channel partner)
        if self.config.lnd.enabled {
            let lnd = LndService::new(
                self.config.lnd.clone(),
                self.config.bitcoind.clone(),
                self.config.data_dir.clone(),
            );
            self.start_service(&lnd).await?;

            // Wait for LND to sync to chain
            info!("Waiting for LND to sync...");
            lnd.wait_synced(DEFAULT_READY_TIMEOUT).await?;

            // Store reference for channel setup later
            self.lnd_service = Some(lnd);
        }

        // 3. Start CLN (BOLT12 paying node, disabled by default)
        if self.config.cln.enabled {
            let cln = ClnService::new(
                self.config.cln.clone(),
                self.config.bitcoind.clone(),
                self.config.data_dir.clone(),
            );
            self.start_service(&cln).await?;
            self.cln_service = Some(cln);
        }

        // 4. Start pool and JDS (skipped in solo mode — JDC connects directly to Bitcoin Core IPC)
        if !self.config.solo_mode {
            // Wait for bitcoind IPC socket to be ready (pool connects immediately on startup)
            let ipc_socket = self.config.bitcoind_data_dir().join("regtest/node.sock");
            let ipc_deadline = std::time::Instant::now() + Duration::from_secs(30);
            while !ipc_socket.exists() {
                if std::time::Instant::now() > ipc_deadline {
                    anyhow::bail!("bitcoind IPC socket not created at {} within 30s", ipc_socket.display());
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            info!("bitcoind IPC socket ready at {}", ipc_socket.display());

            let pool = PoolService::new(
                self.config.pool.clone(),
                self.config.data_dir.clone(),
                self.config.bitcoind_data_dir(),
            );
            self.start_service(&pool).await?;

            // 5. Start JDS
            let jds = JdsService::new(
                self.config.jds.clone(),
                self.config.bitcoind.clone(),
                self.config.data_dir.clone(),
            );
            self.start_service(&jds).await?;
        }

        // 6. Start ehash-jdc (connects to bitcoin-node via IPC)
        let mut jdc = JdcService::new(
            self.config.jdc.clone(),
            self.config.data_dir.clone(),
            self.config.pool.port,
            self.config.jds.port,
            self.config.bitcoind_data_dir(),
        );
        if self.config.solo_mode {
            jdc = jdc.with_solo_mode();
        }

        // 7. Start ehash-mint (receives share reports from JDC)
        if self.config.ehash_mint.enabled {
            let mint = EhashMintService::new(
                self.config.ehash_mint.clone(),
                self.config.bitcoind.clone(),
                self.config.data_dir.clone(),
            )
            .with_ldk(self.config.lnd.enabled);
            self.start_service(&mint).await?;

            // Configure JDC to connect to mint
            jdc = jdc.with_mint(self.config.ehash_mint.sv2_port);
        }

        // 8. Start JDC and translator first (so mining can begin)
        self.start_service(&jdc).await?;

        let mut translator = TranslatorService::new(
            self.config.translator.clone(),
            self.config.data_dir.clone(),
            self.config.jdc.port, // Connect translator to JDC
        )
        .with_ehash_hpub(wallet_hpub.clone());
        if self.config.solo_mode {
            translator = translator.with_solo_mode();
        }
        self.start_service(&translator).await?;

        // Note: mujina is started separately via mprocs for interactive control

        info!("All services started successfully!");
        self.print_status();

        // 9. Setup LND Lightning channel if enabled WITHOUT CLN.
        //    When CLN is also enabled, defer LND channel setup (see setup_lnd_channel()).
        //    Reason: LDK's BOLT12 blinded path generation picks the LND peer as the intro
        //    node when both channels exist, but CLN (the BOLT12 payer) can't route to LND
        //    in regtest → "MissingPaths" error. By setting up LND only after the BOLT12
        //    rotation, CLN can pay LDK's BOLT12 offer while LDK still has only one channel.
        if self.config.ehash_mint.enabled && self.config.lnd.enabled && !self.config.cln.enabled {
            info!("Setting up LND Lightning channel...");
            self.setup_lightning_channel().await?;
            info!("LND Lightning channel ready for payouts!");
        }

        // 10. Setup CLN channel if enabled (for BOLT12 tests)
        if self.config.ehash_mint.enabled && self.config.cln.enabled {
            // Fund LDK on-chain before CLN opens its channel.
            // CLN 25+ opens anchor channels by default; ldk-node rejects inbound anchor
            // channels when the node's spendable on-chain balance < 25k sats (per-channel
            // anchor reserve). LDK funding is deferred here (not in setup_lightning_channel)
            // because LND channel setup is also deferred when CLN is enabled.
            info!("Funding LDK on-chain for CLN anchor channel reserve...");
            self.fund_ldk_on_chain().await?;

            info!("Setting up CLN channel to LDK...");
            self.setup_cln_channel().await?;
            info!("CLN channel ready for BOLT12 payments!");
        }

        Ok(())
    }

    /// Set up the LND→LDK Lightning channel for melt payouts.
    ///
    /// When CLN is also enabled, this MUST be called by the caller AFTER any BOLT12
    /// payments are complete (see `start()` for the reason). When CLN is not enabled,
    /// this is called automatically by `start()`.
    pub async fn setup_lnd_channel(&mut self) -> anyhow::Result<()> {
        if !self.config.ehash_mint.enabled || !self.config.lnd.enabled {
            return Ok(());
        }
        info!("Setting up LND Lightning channel...");
        self.setup_lightning_channel().await?;
        info!("LND Lightning channel ready for payouts!");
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

    /// Setup Lightning channel between LND and ehash-mint's LDK node.
    ///
    /// LND opens the channel to LDK (LND is the funder/initiator). This gives LDK
    /// 500k sats of outbound capacity via the pushed amount, enabling LDK to pay
    /// LND invoices for melt payouts.
    ///
    /// Both LND and LDK are funded on-chain (1 coinbase block each + shared maturity).
    /// LDK needs on-chain funds to satisfy ldk-node's anchor channel reserve requirement
    /// (25k sats per channel) when later accepting the CLN→LDK channel.
    async fn setup_lightning_channel(&mut self) -> anyhow::Result<()> {
        info!("Setting up Lightning channel (LND → LDK)...");

        // 1. Get current block height and sync LDK
        let block_height = self.get_block_count().await?;
        info!("Current block height: {}, waiting for LDK to sync...", block_height);
        self.wait_ldk_synced(block_height).await?;

        // 2. Get LND pubkey, LDK node_id, P2P address, and on-chain address
        let lnd_pubkey = {
            let lnd = self
                .lnd_service
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("LND service not initialized"))?;
            lnd.get_pubkey().await?
        };
        info!("LND pubkey: {}", lnd_pubkey);

        let ldk_node_id = self.get_ldk_node_id().await?;
        let ldk_p2p_addr = format!("127.0.0.1:{}", self.config.ehash_mint.ldk_p2p_port);
        let ldk_address = self.get_ldk_address().await?;
        info!("LDK node_id: {}, P2P addr: {}, address: {}", ldk_node_id, ldk_p2p_addr, ldk_address);

        let lnd_address = {
            let lnd = self
                .lnd_service
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("LND service not initialized"))?;
            lnd.get_new_address().await?
        };
        info!("LND on-chain address: {}", lnd_address);

        // 3. Fund both LND and LDK: mine 1 coinbase block to each, then 100 maturity blocks.
        //    LDK needs on-chain funds (≥25k sats) for the anchor channel reserve requirement
        //    when the CLN→LDK channel opens later.
        info!("Mining coinbase to LND ({}) and LDK ({})...", lnd_address, ldk_address);
        self.mine_coinbase_to(&lnd_address).await?;
        self.mine_coinbase_to(&ldk_address).await?;
        info!("Mining 100 maturity blocks...");
        generate_blocks(&self.config.bitcoind, &self.config.bitcoind_data_dir(), 100).await?;

        // 4. Wait for LDK to sync to new block height
        let block_height = self.get_block_count().await?;
        info!("Block height after funding: {}, waiting for LDK to sync...", block_height);
        self.wait_ldk_synced(block_height).await?;

        // 5. Wait for LND's wallet to be ready with spendable funds
        info!("Waiting for LND funding manager to be ready...");
        {
            let lnd = self
                .lnd_service
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("LND service not initialized"))?;
            lnd.wait_funding_ready(Duration::from_secs(30)).await?;
        }

        // 6. Connect LND to LDK peer
        info!("Connecting LND to LDK: {}@{}", ldk_node_id, ldk_p2p_addr);
        {
            let lnd = self
                .lnd_service
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("LND service not initialized"))?;
            lnd.connect_peer(&ldk_node_id, &ldk_p2p_addr).await?;
        }

        // 7. Open channel from LND to LDK (1M sats, push 500k to LDK for outbound)
        //    --private: unannounced channel (ldk-node rejects announced channels without
        //    announcement addresses configured).
        info!("LND opening 1M sat channel to LDK with 500k push...");
        {
            let lnd = self
                .lnd_service
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("LND service not initialized"))?;
            lnd.open_channel(&ldk_node_id, 1_000_000, Some(500_000)).await?;
        }

        // 8. Mine 6 blocks for channel confirmation
        info!("Mining blocks for channel confirmation...");
        generate_blocks(&self.config.bitcoind, &self.config.bitcoind_data_dir(), 6).await?;

        // 9. Wait for LDK to sync and LDK→LND channel to be usable
        let block_height = self.get_block_count().await?;
        self.wait_ldk_synced(block_height).await?;
        info!("Waiting for LDK channel (counterparty=LND) to be usable...");
        self.wait_channel_active_with_peer(Some(&lnd_pubkey)).await?;

        info!("Lightning channel established successfully (LND→LDK)!");
        Ok(())
    }

    /// Setup CLN channel to the ehash-mint LDK node for BOLT12 testing.
    async fn setup_cln_channel(&mut self) -> anyhow::Result<()> {
        let cln = self
            .cln_service
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("CLN service not initialized"))?;

        info!("Setting up CLN channel to LDK...");

        // 1. Fund CLN node (get address, mine coinbase to it + 100 maturity blocks)
        info!("Funding CLN node...");
        cln.fund_from_bitcoind(&self.config.bitcoind_data_dir()).await?;

        // 2. Wait for LDK to sync after new blocks
        let block_height = self.get_block_count().await?;
        info!("Block height after CLN funding: {}, waiting for LDK to sync...", block_height);
        self.wait_ldk_synced(block_height).await?;

        // 3. Get LDK node_id from the mint API
        let ldk_node_id = self.get_ldk_node_id().await?;
        info!("LDK node_id: {}", ldk_node_id);

        // 4. Get LDK P2P address
        let ldk_addr = format!("127.0.0.1:{}", self.config.ehash_mint.ldk_p2p_port);

        // 5. Wait for CLN to have confirmed on-chain funds (bcli plugin may lag)
        info!("Waiting for CLN to see confirmed funds...");
        cln.wait_for_funds(DEFAULT_READY_TIMEOUT).await?;

        // 6. Connect CLN to LDK peer
        info!("Connecting CLN to LDK: {}@{}", ldk_node_id, ldk_addr);
        cln.connect_peer(&ldk_node_id, &ldk_addr).await?;

        // 6. Open channel from CLN to LDK (1M sats)
        info!("Opening CLN→LDK channel (1M sats)...");
        cln.open_channel(&ldk_node_id, 1_000_000).await?;

        // 7. Mine 6 blocks for confirmation
        info!("Mining blocks for CLN channel confirmation...");
        generate_blocks(&self.config.bitcoind, &self.config.bitcoind_data_dir(), 6).await?;

        // 8. Wait for CLN channel to be active
        let block_height = self.get_block_count().await?;
        self.wait_ldk_synced(block_height).await?;
        info!("Waiting for CLN channel to reach CHANNELD_NORMAL...");
        cln.wait_channel_active(DEFAULT_READY_TIMEOUT).await?;

        info!("CLN channel established successfully!");
        Ok(())
    }

    /// Get the LDK node_id from the LDK web server's status API.
    async fn get_ldk_node_id(&self) -> anyhow::Result<String> {
        let url = format!(
            "http://127.0.0.1:{}/api/status",
            self.config.ehash_mint.ldk_web_port
        );

        let client = reqwest::Client::new();
        let timeout = std::time::Duration::from_secs(30);
        let start = std::time::Instant::now();

        while start.elapsed() < timeout {
            if let Ok(response) = client.get(&url).send().await {
                if let Ok(json) = response.json::<serde_json::Value>().await {
                    if let Some(node_id) = json.get("node_id").and_then(|v| v.as_str()) {
                        return Ok(node_id.to_string());
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }

        anyhow::bail!("Could not get LDK node_id from API within timeout")
    }

    /// Returns the CLN service reference (for BOLT12 operations in tests).
    pub fn cln_service(&self) -> Option<&ClnService> {
        self.cln_service.as_ref()
    }

    /// Get current block count from bitcoind.
    async fn get_block_count(&self) -> anyhow::Result<u32> {
        use tokio::process::Command;

        let data_dir_arg = format!("-datadir={}", self.config.bitcoind_data_dir().display());
        let rpc_port_arg = format!("-rpcport={}", self.config.bitcoind.rpc_port);
        let rpc_user_arg = format!("-rpcuser={}", self.config.bitcoind.rpc_user);
        let rpc_password_arg = format!("-rpcpassword={}", self.config.bitcoind.rpc_password);

        let output = Command::new("bitcoin-cli")
            .args([
                "-regtest",
                &data_dir_arg,
                &rpc_port_arg,
                &rpc_user_arg,
                &rpc_password_arg,
                "getblockcount",
            ])
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("getblockcount failed: {}", stderr);
        }

        let count_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
        count_str.parse().map_err(|e| anyhow::anyhow!("Failed to parse block count: {}", e))
    }

    /// Wait for LDK to sync to a specific block height.
    async fn wait_ldk_synced(&self, target_height: u32) -> anyhow::Result<()> {
        let url = format!(
            "http://127.0.0.1:{}/api/status",
            self.config.ehash_mint.ldk_web_port
        );

        let client = reqwest::Client::new();
        let timeout = std::time::Duration::from_secs(60);
        let start = std::time::Instant::now();

        while start.elapsed() < timeout {
            if let Ok(response) = client.get(&url).send().await {
                if let Ok(json) = response.json::<serde_json::Value>().await {
                    if let Some(height) = json.get("block_height").and_then(|v| v.as_u64()) {
                        if height as u32 >= target_height {
                            info!("LDK synced to block {}", height);
                            return Ok(());
                        }
                        tracing::debug!("LDK at block {}, waiting for {}", height, target_height);
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }

        anyhow::bail!("LDK did not sync to block {} within timeout", target_height)
    }

    /// Mine exactly one coinbase block to the given address.
    ///
    /// Does NOT mine additional maturity blocks. The coinbase reward (50 BTC in regtest)
    /// matures after 100 confirmations; call `generate_blocks(100)` separately.
    async fn mine_coinbase_to(&self, address: &str) -> anyhow::Result<()> {
        use tokio::process::Command;

        let data_dir_arg = format!("-datadir={}", self.config.bitcoind_data_dir().display());
        let rpc_port_arg = format!("-rpcport={}", self.config.bitcoind.rpc_port);
        let rpc_user_arg = format!("-rpcuser={}", self.config.bitcoind.rpc_user);
        let rpc_password_arg = format!("-rpcpassword={}", self.config.bitcoind.rpc_password);

        let output = Command::new("bitcoin-cli")
            .args([
                "-regtest",
                &data_dir_arg,
                &rpc_port_arg,
                &rpc_user_arg,
                &rpc_password_arg,
                "generatetoaddress",
                "1",
                address,
            ])
            .output()
            .await?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("generatetoaddress failed: {}", stderr);
        }

        info!("Mined 1 coinbase block to {}", address);
        Ok(())
    }

    /// Get LDK on-chain address via the web API.
    async fn get_ldk_address(&self) -> anyhow::Result<String> {
        let url = format!(
            "http://127.0.0.1:{}/api/wallet/address",
            self.config.ehash_mint.ldk_web_port
        );

        let client = reqwest::Client::new();
        let response = client.get(&url).send().await?;

        if !response.status().is_success() {
            anyhow::bail!("Failed to get LDK address: {}", response.status());
        }

        let text = response.text().await?;
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(addr) = json["address"].as_str() {
                return Ok(addr.to_string());
            }
        }

        anyhow::bail!("Could not parse LDK address from response: {}", text)
    }


    /// Fund LDK on-chain to satisfy the anchor channel reserve requirement.
    ///
    /// ldk-node requires the node to have ≥25k sats spendable on-chain to accept
    /// inbound anchor channels. Mine 1 coinbase block to LDK's address + 100 maturity
    /// blocks, then wait for LDK to sync.
    async fn fund_ldk_on_chain(&self) -> anyhow::Result<()> {
        let ldk_address = self.get_ldk_address().await?;
        info!("Mining coinbase to LDK address: {}", ldk_address);
        self.mine_coinbase_to(&ldk_address).await?;
        info!("Mining 100 maturity blocks for LDK funding...");
        generate_blocks(&self.config.bitcoind, &self.config.bitcoind_data_dir(), 100).await?;
        let block_height = self.get_block_count().await?;
        self.wait_ldk_synced(block_height).await?;
        info!("LDK funded on-chain (coinbase matured)");
        Ok(())
    }

    /// Wait for an LDK channel to be usable, optionally filtering by peer pubkey.
    ///
    /// When `peer_pubkey` is Some, only a channel with that specific counterparty
    /// counts — this avoids false positives from other channels (e.g. CLN→LDK)
    /// that become usable before the target LDK→LND channel does.
    async fn wait_channel_active_with_peer(
        &self,
        peer_pubkey: Option<&str>,
    ) -> anyhow::Result<()> {
        let url = format!(
            "http://127.0.0.1:{}/api/channels",
            self.config.ehash_mint.ldk_web_port
        );

        let client = reqwest::Client::new();
        let timeout = std::time::Duration::from_secs(60);
        let start = std::time::Instant::now();

        while start.elapsed() < timeout {
            if let Ok(response) = client.get(&url).send().await {
                if let Ok(json) = response.json::<serde_json::Value>().await {
                    if let Some(channels) = json.get("channels").and_then(|c| c.as_array()) {
                        let has_usable = channels.iter().any(|ch| {
                            let usable = ch
                                .get("is_usable")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false);
                            if !usable {
                                return false;
                            }
                            match peer_pubkey {
                                None => true,
                                Some(pk) => ch
                                    .get("counterparty_node_id")
                                    .and_then(|v| v.as_str())
                                    .map(|id| id == pk)
                                    .unwrap_or(false),
                            }
                        });
                        if has_usable {
                            return Ok(());
                        }
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }

        // If we can't verify, just warn and continue
        tracing::warn!(
            "Could not verify channel active status. \
             Channel may still be pending confirmation."
        );
        Ok(())
    }

    /// Stops all services.
    pub async fn stop(&mut self) -> anyhow::Result<()> {
        info!("Stopping ehash development environment...");
        self.manager.stop_all().await?;
        info!("All services stopped");
        Ok(())
    }

    /// Returns a map of running process name → PID for all currently running processes.
    pub fn running_pids(&self) -> std::collections::HashMap<String, u32> {
        self.manager.running_pids()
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
        println!();
        if let Some(hpub) = self.wallet_hpub() {
            println!("Wallet 1 hpub:      {}", hpub);
            println!(
                "Wallet 1 file:      {}/wallet.json",
                self.config.link_dir.display()
            );
        }
        if let Some(hpub) = self.wallet2_hpub() {
            println!("Wallet 2 hpub:      {}", hpub);
            println!(
                "Wallet 2 file:      {}/wallet2.json",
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
            if self.config.lnd.enabled {
                println!(
                    "ehash-mint (LDK):   127.0.0.1:{} (P2P), 127.0.0.1:{} (Web)",
                    self.config.ehash_mint.ldk_p2p_port, self.config.ehash_mint.ldk_web_port
                );
            }
        }
        if self.config.lnd.enabled {
            println!(
                "LND:                127.0.0.1:{} (P2P), 127.0.0.1:{} (RPC), 127.0.0.1:{} (REST)",
                self.config.lnd.listen_port, self.config.lnd.rpc_port, self.config.lnd.rest_port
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
            println!("\n=== CLI Usage (use ehash1/ehash2 aliases in mprocs) ===\n");
            println!("Show wallet:   ehash1 wallet show");
            println!("Query quotes:  ehash1 quotes list");
            println!("Mint tokens:   ehash1 mint --all");
            println!("Check balance: ehash1 balance");
            println!("Send tokens:   ehash1 send <amount>");
            println!("Receive:       ehash2 receive <token>");
        }
        println!();
    }

    /// Stop bitcoind (for RPC failure testing).
    pub async fn stop_bitcoind(&mut self) -> anyhow::Result<()> {
        self.manager.stop("bitcoind").await
    }

    /// Restart bitcoind after it has been stopped.
    ///
    /// Reconnects to the existing data directory so chain state is preserved.
    pub async fn restart_bitcoind(&mut self) -> anyhow::Result<()> {
        let bitcoind = BitcoindService::new(
            self.config.bitcoind.clone(),
            self.config.bitcoind_data_dir(),
        );
        bitcoind.start(&mut self.manager).await?;
        bitcoind.wait_ready(DEFAULT_READY_TIMEOUT).await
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
