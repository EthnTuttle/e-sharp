//! Ehash Mint - Issues ecash tokens for mining shares.
//!
//! This crate provides a daemon that:
//! 1. Listens for Sv2 connections from JDC using Noise protocol
//! 2. Receives EhashShareReport messages containing mining share data
//! 3. Creates pre-paid ecash quotes for each valid share
//! 4. Manages keyset lifecycle for ehash->sat redemptions
//! 5. Serves Cashu HTTP API for token redemption (including NUT-28 quote discovery)
//!
//! # Architecture
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────────────────┐
//! │                          ehash-mint                                  │
//! │                                                                      │
//! │  ┌─────────────┐    ┌──────────────┐    ┌───────────────┐           │
//! │  │ Sv2Listener │───>│ QuoteManager │───>│ CDK Mint      │           │
//! │  │ (Noise TCP) │    │ (amount calc)│    │ (ecash ops)   │           │
//! │  └─────────────┘    └──────────────┘    └───────────────┘           │
//! │        │                   │                    │                    │
//! │        │ BlockFound        │ record_issued      │                    │
//! │        │ ChainTipUpdate    ▼                    ▼                    │
//! │        │            ┌──────────────────────────────┐                 │
//! │        └───────────>│   KeysetLifecycleManager     │                 │
//! │                     │   (state machine, ratios)    │                 │
//! │                     └──────────────────────────────┘                 │
//! │                                    │                                  │
//! │                                    v                                  │
//! │                           ┌───────────────┐                          │
//! │                           │ HTTP API      │                          │
//! │                           │ (Cashu+NUT28) │                          │
//! │                           └───────────────┘                          │
//! └─────────────────────────────────────────────────────────────────────┘
//! ```
//!
//! # Token Amount Formula
//!
//! ```text
//! amount = (share_difficulty / network_difficulty) * base_reward * multiplier
//! ```
//!
//! Where `multiplier` is `block_bonus_multiplier` if a block was found, otherwise 1.
//! Minimum amount is always 1 ehash per valid share.
//!
//! # Example Configuration
//!
//! ```toml
//! [sv2]
//! listen_host = "0.0.0.0"
//! listen_port = 34266
//! authority_public_key = "..."
//! authority_secret_key = "..."
//!
//! [mint]
//! listen_host = "127.0.0.1"
//! listen_port = 8092
//! base_reward = 1000
//! block_bonus_multiplier = 100
//! quote_expiry_secs = 86400
//!
//! [database]
//! type = "sqlite"
//! path = "./ehash-mint.db"
//! ```

pub mod bitcoin;
pub mod boltz;
pub mod cli;
pub mod config;
pub mod error;
pub mod http;
#[cfg(feature = "iroh-transport")]
pub mod iroh_rpc;
pub mod keyset;
pub mod ldk;
pub mod mint;
pub mod mobile;
pub mod sv2;

pub use cli::{CliArgs, Command};
pub use config::Settings;
pub use error::{Error, Result};
pub use http::{
    HttpServer, IrohInfoState, PostMintQuotesByPubkeyRequest, PostMintQuotesByPubkeyResponse,
    INVALID_SIGNATURE_ERROR_CODE,
};
pub use keyset::{
    KeysetLifecycle, KeysetLifecycleConfig, KeysetLifecycleManager, KeysetState, KeysetStore,
    PayoutTrigger,
};
pub use ldk::{Bolt12OfferInfo, Bolt12State};
pub use mint::epoch::{EpochFlush, ShareEpochAccumulator};
use mint::quote::ShareAccepted;
pub use mint::{
    calculate_ehash_amount, is_ehash_unit, legacy_unit, tranche_unit, EhashCdkMint, QuoteManager,
    QuoteRecord, TrancheIssuance, UnitKind, EHASH_PAYMENT_METHOD,
};
pub use sv2::{BlockFoundEvent, NoiseSv2Listener, ShareReport, Sv2Listener};

use std::sync::Arc;
use tracing::{debug, error, info, warn};

use sv2::ChainTipUpdateEvent;

/// The main ehash-mint daemon.
pub struct EhashMintDaemon {
    /// Configuration settings
    settings: Settings,
    /// Quote manager for processing shares
    quote_manager: Arc<QuoteManager>,
    /// Noise Sv2 listener (production, encrypted)
    noise_listener: Arc<NoiseSv2Listener>,
    /// Keyset lifecycle manager
    keyset_manager: Arc<KeysetLifecycleManager>,
}

impl EhashMintDaemon {
    /// Create a new daemon with the given settings.
    ///
    /// # Panics
    /// Panics if the authority keys in the config are invalid.
    pub fn new(settings: Settings) -> Self {
        let quote_manager = Arc::new(QuoteManager::new(
            settings.mint.clone(),
            settings.tranches.clone(),
        ));

        // Parse authority keys from config
        let authority_public_key = settings
            .sv2
            .authority_public_key_bytes()
            .expect("Invalid authority public key in config");
        let authority_secret_key = settings
            .sv2
            .authority_secret_key_bytes()
            .expect("Invalid authority secret key in config");

        let noise_listener = Arc::new(NoiseSv2Listener::new(
            settings.sv2.clone(),
            authority_public_key,
            authority_secret_key,
        ));

        // Initialize keyset lifecycle manager using the same SQLite file CDK uses
        let keyset_store = Arc::new(
            KeysetStore::new(settings.database.path.clone())
                .unwrap_or_else(|e| panic!("Failed to open keyset store: {e}")),
        );

        // Create Bitcoin RPC client if configured (enables orphan detection)
        let keyset_manager = if let Some(ref rpc_config) = settings.bitcoin_rpc {
            match bitcoin::BitcoinRpcClient::new(rpc_config) {
                Ok(rpc_client) => {
                    info!(
                        host = %rpc_config.host,
                        port = rpc_config.port,
                        "Bitcoin RPC client initialized - orphan detection enabled"
                    );
                    Arc::new(KeysetLifecycleManager::with_bitcoin_rpc(
                        settings.keyset.clone(),
                        keyset_store,
                        settings.tranches.clone(),
                        rpc_client,
                    ))
                }
                Err(e) => {
                    warn!(
                        error = %e,
                        "Failed to connect to Bitcoin RPC - orphan detection disabled"
                    );
                    Arc::new(KeysetLifecycleManager::new(
                        settings.keyset.clone(),
                        keyset_store,
                        settings.tranches.clone(),
                    ))
                }
            }
        } else {
            info!("No Bitcoin RPC configured - orphan detection disabled");
            Arc::new(KeysetLifecycleManager::new(
                settings.keyset.clone(),
                keyset_store,
                settings.tranches.clone(),
            ))
        };

        Self {
            settings,
            quote_manager,
            noise_listener,
            keyset_manager,
        }
    }

    /// Run the daemon.
    ///
    /// This starts the Sv2 listener, HTTP server, keyset lifecycle manager,
    /// and share processing loop. Returns when shutdown is signaled or a fatal error occurs.
    pub async fn run(self) -> Result<()> {
        info!("Starting ehash-mint daemon");
        info!(
            "Sv2 listener: {}:{}",
            self.settings.sv2.listen_host, self.settings.sv2.listen_port
        );
        info!(
            "HTTP API: {}:{}",
            self.settings.mint.listen_host, self.settings.mint.listen_port
        );
        info!("Database: {:?}", self.settings.database.path);
        info!("Base reward: {} ehash", self.settings.mint.base_reward);
        info!(
            "Block bonus: {}x",
            self.settings.mint.block_bonus_multiplier
        );
        info!(
            "Coinbase maturity: {} blocks",
            self.settings.keyset.coinbase_maturity_blocks
        );
        info!("Mint fee: {}%", self.settings.keyset.mint_fee_percent);

        // Initialize CDK mint for HTTP API and share processing
        let seed = self
            .settings
            .mint
            .seed_bytes(&self.settings.sv2)
            .map_err(|e| {
                crate::Error::InvalidConfig(format!("Failed to derive mint seed: {}", e))
            })?;

        // Tranche units are a pure function of the tranche index, so a config
        // that drops a tranche still in use would strand its keysets.
        self.keyset_manager
            .validate_tranche_config()
            .await
            .map_err(|e| crate::Error::InvalidConfig(e.to_string()))?;

        // One unit per tranche (`ehash-t{i}`), plus the melt-only legacy `ehash`.
        let tranche_count = self.keyset_manager.tranches().len().max(1);
        let cdk_mint = Arc::new(
            EhashCdkMint::new(
                self.settings.mint.clone(),
                tranche_count,
                self.settings.database.path.clone(),
                seed,
            )
            .await?,
        );

        // Wire up the keyset manager into the melt processor now that both exist.
        // The processor was registered with CDK builder in EhashCdkMint::new() (new_uninit),
        // so CDK's payment_processors map already has the entry — we just need to populate it.
        cdk_mint
            .melt_payment()
            .set_keyset_manager(Arc::clone(&self.keyset_manager))
            .await;

        info!("CDK mint initialized: {}", cdk_mint.info().0);

        // Connect the CDK mint to the QuoteManager for share processing
        self.quote_manager.set_cdk_mint(Arc::clone(&cdk_mint)).await;

        // The lifecycle gates inputs (Expired keysets, the swap guard) and CDK's
        // signed supply is the payout basis.
        cdk_mint.set_lifecycle_store(Arc::clone(self.keyset_manager.store()));
        self.keyset_manager
            .set_supply_source(Arc::clone(&cdk_mint) as Arc<dyn keyset::SupplySource>)
            .await;

        // Each tranche rotates its own unit; CDK deactivates only that unit's
        // previous keyset.
        let cdk_mint_for_rotate = Arc::clone(&cdk_mint);
        let rotate_callback: keyset::RotateCallback = Box::new(move |tranche_index| {
            let cdk_mint = Arc::clone(&cdk_mint_for_rotate);
            Box::pin(async move {
                cdk_mint
                    .rotate_keyset(mint::cdk_mint::tranche_unit(tranche_index), None)
                    .await
                    .map_err(|e| e.to_string())
            })
        });
        self.keyset_manager
            .set_rotate_callback(rotate_callback)
            .await;
        info!("Keyset rotate callback configured");

        // Retire the legacy `ehash` keysets (once), then make every tranche's
        // Active lifecycle row match CDK's active keyset of its unit, then
        // tombstone the legacy unit so nothing more is signed in it.
        match self.keyset_manager.migrate_legacy_units().await {
            Ok(Some(rows)) => info!(count = rows.len(), "Legacy ehash unit migration complete"),
            Ok(None) => debug!("Legacy ehash unit migration already done"),
            Err(e) => {
                return Err(crate::Error::InvalidConfig(format!(
                    "legacy unit migration failed: {e}"
                )))
            }
        }
        let cdk_active: std::collections::HashMap<usize, String> = (0..tranche_count)
            .filter_map(|i| {
                cdk_mint
                    .active_keyset_for_unit(&mint::cdk_mint::tranche_unit(i))
                    .map(|id| (i, id))
            })
            .collect();
        match self.keyset_manager.reconcile_units(&cdk_active).await {
            Ok(adopted) => info!(
                adopted = adopted.len(),
                "Tranche units reconciled with the lifecycle"
            ),
            Err(e) => {
                return Err(crate::Error::InvalidConfig(format!(
                    "tranche unit reconciliation failed: {e}"
                )))
            }
        }
        match cdk_mint.tombstone_legacy_unit().await {
            Ok(Some(id)) => info!(keyset_id = %id, "Legacy ehash unit tombstoned"),
            Ok(None) => debug!("Legacy ehash unit already tombstoned"),
            // Without the tombstone the legacy unit could still sign swap
            // outputs, letting proofs move between legacy tranche cohorts.
            Err(e) => {
                return Err(crate::Error::InvalidConfig(format!(
                    "failed to tombstone the legacy ehash unit: {e}"
                )))
            }
        }

        // Initialize LDK Lightning node if configured
        let bolt12_state = Bolt12State::new();
        let ldk_node: Option<std::sync::Arc<cdk_ldk_node::CdkLdkNode>> = if let (
            Some(ldk_config),
            Some(rpc_config),
        ) = (
            self.settings.ldk.as_ref().filter(|c| c.enabled),
            self.settings.bitcoin_rpc.as_ref(),
        ) {
            info!(
                network = %ldk_config.network,
                listen_addr = %format!("{}:{}", ldk_config.listen_host, ldk_config.listen_port),
                "Initializing LDK Lightning node"
            );

            {
                const MAX_LDK_ATTEMPTS: u32 = 3;
                const LDK_RETRY_DELAY: std::time::Duration = std::time::Duration::from_secs(30);
                let mut started: Option<std::sync::Arc<cdk_ldk_node::CdkLdkNode>> = None;

                for attempt in 1..=MAX_LDK_ATTEMPTS {
                    let node =
                        match ldk::create_ldk_node(ldk_config, rpc_config, cdk_mint.kv_store()) {
                            Ok(n) => n,
                            Err(e) => {
                                warn!(error = %e, attempt, "Failed to create LDK node");
                                if attempt < MAX_LDK_ATTEMPTS {
                                    info!(
                                        "Retrying LDK startup in {}s...",
                                        LDK_RETRY_DELAY.as_secs()
                                    );
                                    tokio::time::sleep(LDK_RETRY_DELAY).await;
                                }
                                continue;
                            }
                        };

                    match ldk::start_ldk_node(node).await {
                        Ok(node_arc) => {
                            info!("LDK Lightning node started - melt payouts enabled");
                            started = Some(node_arc);
                            break;
                        }
                        Err(e) => {
                            warn!(error = %e, attempt, "Failed to start LDK node");
                            if attempt < MAX_LDK_ATTEMPTS {
                                info!("Retrying LDK startup in {}s... (fee estimates may not be ready yet)", LDK_RETRY_DELAY.as_secs());
                                tokio::time::sleep(LDK_RETRY_DELAY).await;
                            }
                        }
                    }
                }

                if let Some(ref started_node) = started {
                    match ldk::create_bolt12_offer(started_node, "ehash mint - fund miner payouts")
                    {
                        Ok(offer_info) => {
                            info!(
                                offer = %offer_info.offer,
                                "BOLT12 offer created - any payment triggers keyset rotation"
                            );
                            bolt12_state.set_offer(offer_info).await;
                        }
                        Err(e) => {
                            warn!(error = %e, "Failed to create BOLT12 offer at startup - will retry when a channel is available");
                        }
                    }
                } else {
                    return Err(Error::Ldk(format!(
                        "LDK node failed to start after {} attempts — \
                             cannot provide coinbase script to JDC via MintConnectionSetup. \
                             Ensure Bitcoin Core RPC is reachable at {}",
                        MAX_LDK_ATTEMPTS,
                        rpc_config.url()
                    )));
                }

                started
            }
        } else {
            if self
                .settings
                .ldk
                .as_ref()
                .map(|c| c.enabled)
                .unwrap_or(false)
            {
                warn!("LDK enabled but Bitcoin RPC not configured - melt payouts disabled");
            } else {
                info!("LDK not configured - melt payouts disabled");
            }
            None
        };

        // Set LN backend on the melt processor that was registered with CDK builder.
        if let Some(ref ldk) = ldk_node {
            cdk_mint
                .melt_payment()
                .set_ln_backend(std::sync::Arc::clone(ldk)
                    as std::sync::Arc<
                        dyn cdk_common::payment::MintPayment<Err = cdk_common::payment::Error>
                            + Send
                            + Sync,
                    >)
                .await;
            info!("LDK backend connected to EhashMeltPayment processor");
        }

        // Resolve melts left pending by a previous run now that the LN backend
        // (if any) can answer status checks.
        match cdk_mint.reconcile_pending_melts().await {
            Ok(0) => {}
            Ok(n) => info!(checked = n, "Reconciled pending ehash melt quotes"),
            Err(e) => warn!(error = %e, "Failed to reconcile pending ehash melt quotes"),
        }

        // Create channels for events
        let (share_tx, share_rx) = async_channel::bounded(1000);
        let (block_found_tx, block_found_rx) = async_channel::bounded::<BlockFoundEvent>(100);
        let (chain_tip_tx, chain_tip_rx) = async_channel::bounded::<ChainTipUpdateEvent>(100);

        // Create LNURL-pay state if configured and LDK node is available
        let lnurl_state = if let (Some(lnurl_config), Some(ref ldk)) = (
            self.settings.lnurl.as_ref().filter(|c| c.enabled),
            &ldk_node,
        ) {
            info!(
                name = %lnurl_config.name,
                domain = %lnurl_config.domain,
                "LNURL-pay Lightning Address enabled: {}@{}",
                lnurl_config.name,
                lnurl_config.domain,
            );
            Some(crate::http::LnurlState {
                ldk_node: std::sync::Arc::clone(ldk),
                domain: lnurl_config.domain.clone(),
                name: lnurl_config.name.clone(),
                min_sendable: lnurl_config.min_sendable_msat,
                max_sendable: lnurl_config.max_sendable_msat,
                comment_allowed: lnurl_config.comment_allowed,
                invoices: std::sync::Arc::new(tokio::sync::RwLock::new(
                    std::collections::HashMap::new(),
                )),
            })
        } else {
            if self
                .settings
                .lnurl
                .as_ref()
                .map(|c| c.enabled)
                .unwrap_or(false)
                && ldk_node.is_none()
            {
                warn!("LNURL-pay enabled but LDK node not available - Lightning Address disabled");
            }
            None
        };

        // Initialize Boltz swap service if configured
        let boltz_service: Option<Arc<boltz::BoltzService>> =
            if let Some(boltz_config) = self.settings.boltz.as_ref().filter(|c| c.enabled) {
                match boltz::BoltzService::new(boltz_config, &self.settings.database.path) {
                    Ok(svc) => {
                        info!(
                            "Boltz swap service enabled (network={})",
                            boltz_config.network
                        );
                        Some(Arc::new(svc))
                    }
                    Err(e) => {
                        warn!(error = %e, "Failed to initialize Boltz service");
                        None
                    }
                }
            } else {
                None
            };

        // Bind the Iroh endpoint BEFORE building the HTTP server so the accept
        // loop and the operator pairing endpoint can share ONE AdmissionPolicy.
        // A pair token minted via POST /v1/iroh/pair-token is therefore the same
        // token the accept loop's `pair` handler validates. (The tokens live in
        // memory only, so the minting surface must be in-process with the loop.)
        //
        // A pair token admits its holder to every Iroh RPC and to SV2 share
        // submission, so the route requires the operator secret and is not
        // mounted at all without one.
        #[cfg(feature = "iroh-transport")]
        let pair_token_secret = self
            .settings
            .iroh
            .resolve_pair_token_secret()
            .map_err(crate::Error::InvalidConfig)?;
        let iroh_info_state = IrohInfoState::new();
        let iroh_info_state_setter = iroh_info_state.clone();
        #[cfg(feature = "iroh-transport")]
        let (iroh_split, iroh_pairing_state) = {
            let config_dir = self
                .settings
                .database
                .path
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .to_path_buf();
            match iroh_rpc::start_iroh_endpoint(&config_dir).await {
                Ok(endpoint) => {
                    iroh_info_state_setter
                        .set(endpoint.node_id().to_string())
                        .await;
                    let (ep, admission) = endpoint.into_parts();
                    let admission = Arc::new(tokio::sync::Mutex::new(admission));
                    let pairing_state = match &pair_token_secret {
                        Some(secret) => {
                            info!("Iroh pair-token endpoint enabled (operator secret required)");
                            Some(crate::http::IrohPairingState::new(
                                Arc::clone(&admission),
                                iroh_info_state.clone(),
                                secret,
                            ))
                        }
                        None => {
                            info!(
                                "No [iroh] pair_token_secret configured - \
                                 POST /v1/iroh/pair-token is not served"
                            );
                            None
                        }
                    };
                    (Some((ep, admission)), pairing_state)
                }
                Err(e) => {
                    warn!(error = %e, "Failed to start Iroh endpoint - remote RPC disabled");
                    (None, None)
                }
            }
        };

        // Start the HTTP server with keyset lifecycle endpoints and BOLT12 offer
        let bolt12_state_for_retry = bolt12_state.clone();
        let mut http_server = HttpServer::new(
            &self.settings.mint,
            Arc::clone(cdk_mint.mint()),
            Arc::clone(&self.quote_manager),
        )
        .with_keyset_manager(Arc::clone(&self.keyset_manager))
        .with_bolt12_state(bolt12_state)
        .with_iroh_info_state(iroh_info_state);
        #[cfg(feature = "iroh-transport")]
        if let Some(pairing_state) = iroh_pairing_state {
            http_server = http_server.with_iroh_pairing_state(pairing_state);
        }
        if let Some(lnurl_state) = lnurl_state {
            http_server = http_server.with_lnurl_state(lnurl_state);
        }
        if let Some(ref boltz) = boltz_service {
            http_server = http_server.with_boltz_state(crate::http::BoltzState {
                service: Arc::clone(boltz),
            });
        }
        let http_handle = tokio::spawn(async move {
            if let Err(e) = http_server.run().await {
                error!("HTTP server error: {}", e);
            }
        });

        // Clone channels for use by the Iroh SV2 handler (if enabled).
        #[cfg(feature = "iroh-transport")]
        let share_tx_iroh = share_tx.clone();
        #[cfg(feature = "iroh-transport")]
        let block_found_tx_iroh = block_found_tx.clone();
        #[cfg(feature = "iroh-transport")]
        let chain_tip_tx_iroh = chain_tip_tx.clone();

        // Start the Noise Sv2 listener with event channels
        let listener = self.noise_listener.clone();
        let ldk_for_listener = ldk_node.clone();
        let listener_handle = tokio::spawn(async move {
            if let Err(e) = listener
                .run(
                    share_tx,
                    Some(block_found_tx),
                    Some(chain_tip_tx),
                    ldk_for_listener,
                )
                .await
            {
                error!("Noise Sv2 listener error: {}", e);
            }
        });

        // Start the share processing loop (also records credited issuance
        // to the keyset manager; informational, payout uses signed supply)
        let quote_manager = self.quote_manager.clone();
        let keyset_manager_for_shares = self.keyset_manager.clone();
        let processor_handle = tokio::spawn(async move {
            Self::process_shares(share_rx, quote_manager, keyset_manager_for_shares).await;
        });

        // Start block found event processor
        let keyset_manager_for_blocks = self.keyset_manager.clone();
        let block_processor_handle = tokio::spawn(async move {
            Self::process_block_found_events(block_found_rx, keyset_manager_for_blocks).await;
        });

        // Start chain tip event processor
        let keyset_manager_for_tips = self.keyset_manager.clone();
        let chain_tip_handle = tokio::spawn(async move {
            Self::process_chain_tip_events(chain_tip_rx, keyset_manager_for_tips).await;
        });

        // Start BOLT12 payment listener if LDK is available
        let bolt12_handle = if let Some(ref ldk) = ldk_node {
            let ldk_for_payments = Arc::clone(ldk);
            let keyset_manager_for_ln = Arc::clone(&self.keyset_manager);
            Some(tokio::spawn(async move {
                Self::process_bolt12_payments(ldk_for_payments, keyset_manager_for_ln).await;
            }))
        } else {
            None
        };

        // Retry BOLT12 offer creation if it failed at startup (no channel yet)
        if let Some(ref ldk) = ldk_node {
            let ldk_for_offer = Arc::clone(ldk);
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
                    if bolt12_state_for_retry.get_offer().await.is_some() {
                        break; // Already have an offer
                    }
                    match ldk::create_bolt12_offer(
                        &ldk_for_offer,
                        "ehash mint - fund miner payouts",
                    ) {
                        Ok(offer_info) => {
                            info!(
                                offer = %offer_info.offer,
                                "BOLT12 offer created (retry) - any payment triggers keyset rotation"
                            );
                            bolt12_state_for_retry.set_offer(offer_info).await;
                            break;
                        }
                        Err(e) => {
                            tracing::debug!(error = %e, "BOLT12 offer retry failed - no channel yet");
                        }
                    }
                }
            });
        }

        // Start the Iroh accept loop if the endpoint bound successfully above.
        // The endpoint + shared AdmissionPolicy were split earlier so the HTTP
        // pairing endpoint could share the same policy instance.
        #[cfg(feature = "iroh-transport")]
        let iroh_handle = match iroh_split {
            Some((ep, admission)) => {
                let handler = Arc::new(iroh_rpc::MintRpcHandler {
                    ldk_node: ldk_node.clone(),
                    keyset_manager: Some(Arc::clone(&self.keyset_manager)),
                    quote_manager: Some(Arc::clone(&self.quote_manager)),
                    cdk_mint: Some(Arc::clone(cdk_mint.mint())),
                });

                // Build SV2 handler so Iroh connections can enter the Noise
                // pipeline alongside TCP connections.
                let authority_public_key = self
                    .settings
                    .sv2
                    .authority_public_key_bytes()
                    .expect("Invalid authority public key");
                let authority_secret_key = self
                    .settings
                    .sv2
                    .authority_secret_key_bytes()
                    .expect("Invalid authority secret key");

                let sv2_handler = Some(iroh_rpc::Sv2IrohHandler {
                    authority_public_key,
                    authority_secret_key,
                    share_tx: share_tx_iroh.clone(),
                    block_found_tx: Some(block_found_tx_iroh.clone()),
                    chain_tip_tx: Some(chain_tip_tx_iroh.clone()),
                    ldk_node: ldk_node.clone(),
                    handshake_timeout_secs: self.settings.sv2.handshake_timeout_secs,
                    min_difficulty_ratio: self.settings.sv2.min_difficulty_ratio,
                });

                Some(tokio::spawn(iroh_rpc::run_iroh_accept_loop(
                    ep,
                    admission,
                    handler,
                    sv2_handler,
                )))
            }
            None => None,
        };
        #[cfg(not(feature = "iroh-transport"))]
        let iroh_handle: Option<tokio::task::JoinHandle<()>> = None;
        #[cfg(not(feature = "iroh-transport"))]
        let _ = iroh_info_state_setter;

        // Start epoch drain task — flushes accumulated shares to DB every 5s
        let epoch_accumulator = self.quote_manager.epoch_accumulator();
        let cdk_mint_for_epoch = Arc::clone(&cdk_mint);
        let keyset_manager_for_epoch = Arc::clone(&self.keyset_manager);
        let epoch_drain_handle = tokio::spawn(async move {
            let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(5));
            loop {
                interval.tick().await;
                let flushes = {
                    let mut acc = epoch_accumulator.write().await;
                    acc.drain_ready(std::time::Instant::now())
                };
                if !flushes.is_empty() {
                    let flush_count = flushes.len();
                    let total_amount: u64 = flushes.iter().map(|f| f.total_amount).sum();

                    // Record tranche amounts in keyset manager before committing
                    // (already recorded per-share in process_shares, so skip here)

                    match cdk_mint_for_epoch.batch_create_quotes(flushes).await {
                        Ok(quotes) => {
                            info!(
                                quotes = quotes.len(),
                                miners = flush_count,
                                total_amount,
                                "Epoch batch committed"
                            );
                        }
                        Err(e) => {
                            error!(error = %e, "Epoch batch commit failed");
                        }
                    }
                    let _ = &keyset_manager_for_epoch;
                }
            }
        });

        // Start periodic cleanup and maintenance task
        let cleanup_manager = self.quote_manager.clone();
        let maintenance_manager = self.keyset_manager.clone();
        let maintenance_interval_secs = self.keyset_manager.config().state_check_interval_secs;
        let cleanup_handle = tokio::spawn(async move {
            let mut interval =
                tokio::time::interval(tokio::time::Duration::from_secs(maintenance_interval_secs));
            loop {
                interval.tick().await;

                // Quote cleanup
                cleanup_manager.cleanup_expired().await;
                let stats = cleanup_manager.get_stats().await;
                info!("Quote manager stats: {}", stats);

                // Keyset lifecycle maintenance
                match maintenance_manager.run_maintenance().await {
                    Ok(report) => {
                        if report.expired_keysets > 0 || report.pruned_chain_tips > 0 {
                            info!(
                                expired = report.expired_keysets,
                                pruned_tips = report.pruned_chain_tips,
                                "Keyset maintenance complete"
                            );
                        }
                    }
                    Err(e) => {
                        warn!(error = %e, "Keyset maintenance error");
                    }
                }
            }
        });

        // Poll our own Bitcoin node for the chain tip. This is what makes
        // difficulty-epoch separation independent of JDC: even with no miners
        // connected, the mint sees a retarget and rotates keysets forward so
        // pre- and post-retarget shares never share a payout pool.
        let chain_tip_poll_handle = if self.keyset_manager.has_bitcoin_rpc() {
            let poll_manager = self.keyset_manager.clone();
            let poll_interval_secs = self
                .keyset_manager
                .config()
                .retarget_poll_interval_secs
                .max(1);

            info!(
                interval_secs = poll_interval_secs,
                "Starting Bitcoin chain tip poller for difficulty-epoch tracking"
            );

            Some(tokio::spawn(async move {
                let mut interval =
                    tokio::time::interval(tokio::time::Duration::from_secs(poll_interval_secs));
                loop {
                    interval.tick().await;

                    match poll_manager.poll_chain_tip().await {
                        Ok(Some(tip)) => {
                            debug!(
                                height = tip.height,
                                n_bits = format_args!("0x{:08x}", tip.n_bits),
                                difficulty = tip.difficulty,
                                "Polled chain tip from Bitcoin RPC"
                            );
                        }
                        Ok(None) => {
                            // RPC went away between the check above and now.
                            debug!("Chain tip poll skipped - no Bitcoin RPC");
                        }
                        Err(e) => {
                            warn!(error = %e, "Chain tip poll failed - will retry");
                        }
                    }
                }
            }))
        } else {
            info!("No Bitcoin RPC configured - relying on Sv2 chain tip updates for retarget detection");
            None
        };

        // Wait for shutdown signal
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("Received shutdown signal");
            }
            _ = http_handle => {
                warn!("HTTP server stopped unexpectedly");
            }
            _ = listener_handle => {
                warn!("Sv2 listener stopped unexpectedly");
            }
            _ = processor_handle => {
                warn!("Share processor stopped unexpectedly");
            }
            _ = block_processor_handle => {
                warn!("Block processor stopped unexpectedly");
            }
            _ = chain_tip_handle => {
                warn!("Chain tip processor stopped unexpectedly");
            }
            _ = async {
                if let Some(handle) = bolt12_handle {
                    handle.await.ok();
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                warn!("BOLT12 payment processor stopped unexpectedly");
            }
            _ = async {
                if let Some(handle) = iroh_handle {
                    handle.await.ok();
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                warn!("Iroh RPC endpoint stopped unexpectedly");
            }
        }

        // Shutdown
        self.noise_listener.shutdown();
        epoch_drain_handle.abort();
        cleanup_handle.abort();
        if let Some(handle) = chain_tip_poll_handle {
            handle.abort();
        }

        info!("ehash-mint daemon stopped");
        Ok(())
    }

    /// Process incoming share reports.
    ///
    /// Share acceptance stays ordered, but issuance accounting is coalesced:
    /// whatever is already queued (up to `SHARE_ISSUANCE_BATCH_SIZE`) is
    /// recorded with one rotation-lock hold and one SQLite transaction.
    async fn process_shares(
        share_rx: async_channel::Receiver<sv2::listener::ShareReportEvent>,
        quote_manager: Arc<QuoteManager>,
        keyset_manager: Arc<KeysetLifecycleManager>,
    ) {
        const SHARE_ISSUANCE_BATCH_SIZE: usize = 256;

        info!("Share processor started");

        while let Ok(first_event) = share_rx.recv().await {
            let mut events = Vec::with_capacity(SHARE_ISSUANCE_BATCH_SIZE);
            events.push(first_event);

            // Drain only what is already queued. Waiting for a full batch would
            // add latency to the common low-volume case.
            while events.len() < SHARE_ISSUANCE_BATCH_SIZE {
                match share_rx.try_recv() {
                    Ok(event) => events.push(event),
                    Err(_) => break,
                }
            }

            let mut credits: Vec<(usize, u64)> = Vec::with_capacity(events.len());

            for event in &events {
                match quote_manager.process_share(&event.report).await {
                    Ok(ShareAccepted::Queued {
                        amount,
                        tranche_index,
                    }) => {
                        debug!(
                            connection_id = event.connection_id,
                            amount,
                            tranche_index,
                            block_found = event.report.block_found,
                            "Share queued in epoch"
                        );
                        credits.push((tranche_index, amount));
                    }
                    Ok(ShareAccepted::AccumulatedAndFlushed { amount }) => {
                        debug!(
                            connection_id = event.connection_id,
                            amount, "Sub-floor threshold crossed, Iron entry queued"
                        );
                        credits.push((0, amount));
                    }
                    Ok(ShareAccepted::Accumulated) => {
                        debug!(
                            connection_id = event.connection_id,
                            "Share accumulated in sub-floor buffer"
                        );
                    }
                    Err(Error::DuplicateShare(hash)) => {
                        warn!(
                            connection_id = event.connection_id,
                            share_hash = %hash,
                            "Duplicate share rejected"
                        );
                    }
                    Err(e) => {
                        error!(
                            connection_id = event.connection_id,
                            error = %e,
                            "Failed to process share"
                        );
                    }
                }
            }

            if let Err(e) = keyset_manager
                .record_issued_batch_for_tranches(&credits)
                .await
            {
                warn!(
                    credits = credits.len(),
                    error = %e,
                    "Failed to record issued tokens in keyset manager"
                );
            }
        }

        info!("Share processor stopped");
    }

    /// Process block found events for keyset lifecycle.
    async fn process_block_found_events(
        block_rx: async_channel::Receiver<BlockFoundEvent>,
        keyset_manager: Arc<KeysetLifecycleManager>,
    ) {
        info!("Block found processor started");

        while let Ok(event) = block_rx.recv().await {
            info!(
                connection_id = event.connection_id,
                share_hash = %hex::encode(&event.share_hash[..8]),
                difficulty_ratio = event.difficulty_ratio,
                "Processing block found event"
            );

            // The share hash IS the block hash for a winning share that met the difficulty threshold.
            let block_hash = event.share_hash;

            // Height and parent come from the Bitcoin node. If it cannot place
            // the block yet, the height is HEIGHT_UNKNOWN: the keysets still
            // rotate now, but no confirmations are counted until the node
            // answers (see `check_confirmations`).
            let (height, prev_hash) = keyset_manager.found_block_position(&block_hash).await;

            match keyset_manager
                .handle_block_found(block_hash, prev_hash, height)
                .await
            {
                Ok(new_keyset_id) => {
                    info!(
                        new_keyset_id = %new_keyset_id,
                        "Keyset rotated after block found"
                    );
                }
                Err(e) => {
                    warn!(
                        error = %e,
                        "Block found handling incomplete (rotation may not be configured)"
                    );
                }
            }
        }

        info!("Block found processor stopped");
    }

    /// Process chain tip update events for keyset lifecycle.
    async fn process_chain_tip_events(
        chain_tip_rx: async_channel::Receiver<ChainTipUpdateEvent>,
        keyset_manager: Arc<KeysetLifecycleManager>,
    ) {
        info!("Chain tip processor started");

        while let Ok(event) = chain_tip_rx.recv().await {
            debug!(
                connection_id = event.connection_id,
                height = event.height,
                prev_hash = %hex::encode(&event.prev_hash[..8]),
                n_bits = format_args!("0x{:08x}", event.n_bits),
                "Processing chain tip update"
            );

            // Zero is not a valid compact target, so it doubles as "sender did not
            // supply nBits" (an older JDC build predating the widened message).
            let n_bits = (event.n_bits != 0).then_some(event.n_bits);

            if let Err(e) = keyset_manager
                .record_chain_tip(event.height, event.prev_hash, n_bits)
                .await
            {
                warn!(
                    height = event.height,
                    error = %e,
                    "Failed to record chain tip"
                );
            }
        }

        info!("Chain tip processor stopped");
    }

    /// Process incoming BOLT12 payments for keyset lifecycle.
    ///
    /// Any incoming BOLT12 payment to the mint's offer triggers keyset rotation
    /// and enables immediate melting at the calculated ehash:sat ratio.
    async fn process_bolt12_payments(
        ldk_node: Arc<cdk_ldk_node::CdkLdkNode>,
        keyset_manager: Arc<KeysetLifecycleManager>,
    ) {
        use cdk_common::payment::MintPayment;
        use futures::StreamExt;

        info!("BOLT12 payment processor started");

        // Get the payment event stream
        let stream = match ldk_node.wait_payment_event().await {
            Ok(s) => s,
            Err(e) => {
                error!(error = %e, "Failed to get payment event stream");
                return;
            }
        };

        // Pin the stream for polling
        let mut stream = stream;

        while let Some(event) = stream.next().await {
            match event {
                cdk_common::payment::Event::PaymentReceived(payment) => {
                    // Convert msat to sats
                    let amount_msat: u64 = payment.payment_amount.value();
                    let amount_sats = amount_msat / 1000;

                    // Parse payment hash from payment_id (hex string)
                    let payment_hash: [u8; 32] = match hex::decode(&payment.payment_id) {
                        Ok(bytes) if bytes.len() == 32 => {
                            let mut arr = [0u8; 32];
                            arr.copy_from_slice(&bytes);
                            arr
                        }
                        _ => {
                            warn!(
                                payment_id = %payment.payment_id,
                                "Invalid payment hash format"
                            );
                            continue;
                        }
                    };

                    info!(
                        payment_id = %payment.payment_id,
                        amount_sats = amount_sats,
                        payment_identifier = ?payment.payment_identifier,
                        "Received BOLT12 payment - triggering keyset rotation"
                    );

                    // Handle the LN payment (triggers rotation)
                    match keyset_manager
                        .handle_ln_payment(payment_hash, amount_sats)
                        .await
                    {
                        Ok(Some(new_keyset_id)) => {
                            info!(
                                new_keyset_id = %new_keyset_id,
                                amount_sats = amount_sats,
                                "Keyset rotated after BOLT12 payment - melting now available"
                            );
                        }
                        Ok(None) => {
                            // This shouldn't happen since we removed the threshold
                            debug!(
                                amount_sats = amount_sats,
                                "BOLT12 payment processed (no rotation)"
                            );
                        }
                        Err(e) => {
                            warn!(
                                error = %e,
                                amount_sats = amount_sats,
                                "Failed to handle BOLT12 payment"
                            );
                        }
                    }
                }
                cdk_common::payment::Event::PaymentSuccessful { .. }
                | cdk_common::payment::Event::PaymentFailed { .. } => {
                    // Outgoing payment events are handled by CDK's melt flow directly.
                }
            }
        }

        info!("BOLT12 payment processor stopped");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{MintConfig, TrancheConfig};
    use crate::sv2::listener::{ShareReportData, ShareReportEvent};

    fn test_mint_config() -> MintConfig {
        MintConfig {
            listen_host: "127.0.0.1".to_string(),
            listen_port: 8092,
            name: "Test".to_string(),
            description: "Test mint".to_string(),
            base_reward: 100,
            block_bonus_multiplier: 100,
            quote_expiry_secs: 86400,
            mint_seed: None,
        }
    }

    fn test_tranches() -> Vec<TrancheConfig> {
        vec![TrancheConfig {
            floor: 0.0,
            ceiling: 10.0,
            base_reward: 100,
            weight: 1,
        }]
    }

    #[tokio::test]
    async fn process_shares_batches_issuance_without_losing_credits() {
        let mint_config = test_mint_config();
        let tranches = test_tranches();
        let expected_per_share = crate::calculate_ehash_amount(1.0, false, &tranches, &mint_config)
            .expect("share amount")
            .amount;

        let quote_manager = Arc::new(QuoteManager::new(mint_config, tranches.clone()));
        let store = Arc::new(KeysetStore::new_in_memory());
        let keyset_manager = Arc::new(KeysetLifecycleManager::new(
            KeysetLifecycleConfig::default(),
            Arc::clone(&store),
            tranches,
        ));
        keyset_manager
            .initialize_active_keysets("keyset0".to_string())
            .await
            .unwrap();

        let (share_tx, share_rx) = async_channel::unbounded();
        let processor = tokio::spawn(EhashMintDaemon::process_shares(
            share_rx,
            Arc::clone(&quote_manager),
            Arc::clone(&keyset_manager),
        ));

        const SHARES: u64 = 100;
        for i in 0..SHARES {
            let mut share_hash = [0u8; 32];
            share_hash[..8].copy_from_slice(&i.to_le_bytes());
            share_tx
                .send(ShareReportEvent {
                    connection_id: i,
                    report: ShareReportData {
                        pubkey: vec![0x02; 33],
                        share_hash: share_hash.to_vec(),
                        difficulty_ratio: 1.0,
                        block_found: false,
                    },
                })
                .await
                .unwrap();
        }
        drop(share_tx);
        processor.await.unwrap();

        let active = store.get_active_for_tranche(0).await.unwrap();
        assert_eq!(
            active.total_issued_ehash,
            SHARES * expected_per_share,
            "every accepted share must be credited exactly once"
        );
    }
}
