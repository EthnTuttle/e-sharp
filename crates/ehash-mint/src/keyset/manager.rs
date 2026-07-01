//! Keyset lifecycle manager - coordinates state transitions.

use super::config::KeysetLifecycleConfig;
use super::state::{KeysetId, KeysetLifecycle, KeysetState, PayoutTrigger, StateTransitionError};
use super::store::{KeysetStore, StoreError};
use crate::bitcoin::{BitcoinRpcClient, BitcoinRpcError};
use crate::config::TrancheConfig;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

/// Manager for keyset lifecycle transitions.
///
/// This is the main coordination point for the keyset state machine.
/// It handles:
/// - Creating new keysets
/// - Rotating keysets on block found or LN payment
/// - Tracking block confirmations
/// - Detecting orphaned blocks
/// - Managing orphan bucketing
/// - Transitioning keysets to melting and expired states
pub struct KeysetLifecycleManager {
    /// Configuration
    config: KeysetLifecycleConfig,
    /// Difficulty tranche configuration
    tranches: Vec<TrancheConfig>,
    /// Persistent store
    store: Arc<KeysetStore>,
    /// Callback to rotate CDK keyset (injected dependency)
    rotate_callback: Arc<RwLock<Option<RotateCallback>>>,
    /// Bitcoin RPC client for orphan detection (optional)
    bitcoin_rpc: Option<BitcoinRpcClient>,
}

/// Callback type for rotating CDK keysets.
pub type RotateCallback = Box<dyn Fn() -> futures::future::BoxFuture<'static, Result<KeysetId, String>> + Send + Sync>;

impl KeysetLifecycleManager {
    /// Create a new lifecycle manager.
    pub fn new(
        config: KeysetLifecycleConfig,
        store: Arc<KeysetStore>,
        tranches: Vec<TrancheConfig>,
    ) -> Self {
        Self {
            config,
            tranches,
            store,
            rotate_callback: Arc::new(RwLock::new(None)),
            bitcoin_rpc: None,
        }
    }

    /// Create a new lifecycle manager with Bitcoin RPC client.
    pub fn with_bitcoin_rpc(
        config: KeysetLifecycleConfig,
        store: Arc<KeysetStore>,
        tranches: Vec<TrancheConfig>,
        bitcoin_rpc: BitcoinRpcClient,
    ) -> Self {
        Self {
            config,
            tranches,
            store,
            rotate_callback: Arc::new(RwLock::new(None)),
            bitcoin_rpc: Some(bitcoin_rpc),
        }
    }

    /// Get the tranche configuration.
    pub fn tranches(&self) -> &[TrancheConfig] {
        &self.tranches
    }

    /// Set the callback used to rotate CDK keysets.
    pub async fn set_rotate_callback(&self, callback: RotateCallback) {
        let mut cb = self.rotate_callback.write().await;
        *cb = Some(callback);
    }

    /// Get the config.
    pub fn config(&self) -> &KeysetLifecycleConfig {
        &self.config
    }

    /// Get the store.
    pub fn store(&self) -> &Arc<KeysetStore> {
        &self.store
    }

    /// Initialize active keysets — one per configured tranche.
    /// Called at startup. Skips any tranche that already has an active keyset.
    /// The provided `first_keyset_id` is used for tranche 0; additional tranches
    /// are created via `rotate_cdk_keyset()`.
    pub async fn initialize_active_keysets(&self, first_keyset_id: KeysetId) -> Result<(), ManagerError> {
        let num_tranches = self.tranches.len().max(1);

        for tranche_idx in 0..num_tranches {
            // Skip if this tranche already has an active keyset
            if let Some(existing) = self.store.get_active_for_tranche(tranche_idx).await {
                info!(
                    keyset_id = %existing.keyset_id,
                    tranche_index = tranche_idx,
                    state = %existing.state.name(),
                    "Found existing keyset lifecycle for tranche"
                );
                continue;
            }

            let keyset_id = if tranche_idx == 0 {
                first_keyset_id.clone()
            } else {
                self.rotate_cdk_keyset().await?
            };

            let lifecycle = KeysetLifecycle::new_active(keyset_id.clone(), tranche_idx);
            self.store.upsert(lifecycle).await?;

            info!(keyset_id = %keyset_id, tranche_index = tranche_idx, "Initialized active keyset lifecycle for tranche");
        }

        Ok(())
    }

    /// Record ehash tokens issued against the active keyset for a specific tranche.
    pub async fn record_issued_for_tranche(
        &self,
        tranche_index: usize,
        amount: u64,
    ) -> Result<u64, ManagerError> {
        let active = self
            .store
            .get_active_for_tranche(tranche_index)
            .await
            .ok_or(ManagerError::NoActiveKeyset)?;

        let total = self.store.record_issued(&active.keyset_id, amount).await?;

        debug!(
            keyset_id = %active.keyset_id,
            tranche_index = tranche_index,
            amount = amount,
            total = total,
            "Recorded issued ehash"
        );

        Ok(total)
    }

    /// Record ehash tokens issued against the first active keyset (backward compat).
    pub async fn record_issued(&self, amount: u64) -> Result<u64, ManagerError> {
        let active = self
            .store
            .get_active()
            .await
            .ok_or(ManagerError::NoActiveKeyset)?;

        let total = self.store.record_issued(&active.keyset_id, amount).await?;

        debug!(
            keyset_id = %active.keyset_id,
            amount = amount,
            total = total,
            "Recorded issued ehash"
        );

        Ok(total)
    }

    /// Handle a block found event - rotate all active tranche keysets and enter calculating state.
    ///
    /// Returns the ID of the first new active keyset (tranche 0).
    pub async fn handle_block_found(
        &self,
        block_hash: [u8; 32],
        prev_hash: [u8; 32],
        found_at_height: u64,
    ) -> Result<KeysetId, ManagerError> {
        info!(
            block_hash = %hex::encode(block_hash),
            prev_hash = %hex::encode(prev_hash),
            height = found_at_height,
            "Handling block found event"
        );

        let actives = self.store.get_all_active().await;
        if actives.is_empty() {
            return Err(ManagerError::NoActiveKeyset);
        }

        let mut first_new_id = None;

        for mut active in actives {
            let old_keyset_id = active.keyset_id.clone();
            let tranche_idx = active.tranche_index;

            active.transition_to_calculating_block(block_hash, prev_hash, found_at_height)?;
            self.store.update(active).await?;

            info!(
                keyset_id = %old_keyset_id,
                tranche_index = tranche_idx,
                "Transitioned keyset to Calculating (block found)"
            );

            let new_keyset_id = self.rotate_cdk_keyset().await?;

            // Guard: if CDK returns the same keyset ID, skip to preserve Calculating state.
            if new_keyset_id == old_keyset_id {
                warn!(
                    keyset_id = %old_keyset_id,
                    "CDK returned same keyset ID for rotation — skipping new Active lifecycle \
                     to preserve Calculating state"
                );
                if first_new_id.is_none() {
                    first_new_id = Some(new_keyset_id);
                }
                continue;
            }

            let new_lifecycle = KeysetLifecycle::new_active(new_keyset_id.clone(), tranche_idx);
            self.store.upsert(new_lifecycle).await?;

            debug!(
                old_keyset_id = %old_keyset_id,
                new_keyset_id = %new_keyset_id,
                tranche_index = tranche_idx,
                "Tranche rotated on block found"
            );

            if first_new_id.is_none() {
                first_new_id = Some(new_keyset_id);
            }
        }

        let result_id = first_new_id.ok_or(ManagerError::NoActiveKeyset)?;
        info!(new_keyset_id = %result_id, "Block found rotation complete");
        Ok(result_id)
    }

    /// Handle an LN payment event - rotate all active tranche keysets and enter calculating state.
    ///
    /// Any incoming BOLT12 payment triggers keyset rotation, regardless of amount.
    /// The payment amount determines the ehash:sat ratio for the keysets entering Melting.
    ///
    /// Returns the ID of the first new active keyset (tranche 0).
    pub async fn handle_ln_payment(
        &self,
        payment_hash: [u8; 32],
        amount_sats: u64,
    ) -> Result<Option<KeysetId>, ManagerError> {
        if amount_sats == 0 {
            debug!("Zero-amount payment, not rotating");
            return Ok(None);
        }

        info!(
            payment_hash = %hex::encode(payment_hash),
            amount_sats = amount_sats,
            "Handling LN payment event - triggering keyset rotation"
        );

        let actives = self.store.get_all_active().await;
        if actives.is_empty() {
            return Err(ManagerError::NoActiveKeyset);
        }

        let mut first_new_id = None;

        for mut active in actives {
            let old_keyset_id = active.keyset_id.clone();
            let tranche_idx = active.tranche_index;

            active.transition_to_calculating_ln(payment_hash, amount_sats)?;
            self.store.update(active).await?;

            info!(
                keyset_id = %old_keyset_id,
                tranche_index = tranche_idx,
                "Transitioned keyset to Calculating (LN payment)"
            );

            // For LN payments, immediately transition to melting since we know the amount
            self.transition_to_melting(&old_keyset_id, amount_sats).await?;

            let new_keyset_id = self.rotate_cdk_keyset().await?;
            let new_lifecycle = KeysetLifecycle::new_active(new_keyset_id.clone(), tranche_idx);
            self.store.upsert(new_lifecycle).await?;

            debug!(
                old_keyset_id = %old_keyset_id,
                new_keyset_id = %new_keyset_id,
                tranche_index = tranche_idx,
                "Tranche rotated on LN payment"
            );

            if first_new_id.is_none() {
                first_new_id = Some(new_keyset_id);
            }
        }

        info!("LN payment rotation complete");
        Ok(first_new_id)
    }

    /// Handle a network difficulty retarget — rotate and bucket forward.
    ///
    /// Bitcoin retargets every 2016 blocks. When detected, all N active tranche
    /// keysets rotate to Calculating and immediately bucket forward (per-tranche
    /// orphan bucket). No sats enter the system — the issued ehash from the old
    /// epoch combines with the next confirmed payout round.
    ///
    /// This prevents economic distortion: a `difficulty_ratio` of 0.01 under
    /// difficulty 50T represents different absolute work than 0.01 under 80T.
    /// Epoch separation ensures the weighted ratio at redemption reflects the
    /// correct economic reality for all shares in the pool.
    pub async fn handle_difficulty_retarget(
        &self,
        retarget_height: u64,
        new_difficulty: f64,
    ) -> Result<(), ManagerError> {
        info!(
            retarget_height = retarget_height,
            new_difficulty = new_difficulty,
            "Handling difficulty retarget - rotating and bucketing forward"
        );

        let actives = self.store.get_all_active().await;
        if actives.is_empty() {
            return Err(ManagerError::NoActiveKeyset);
        }

        for mut active in actives {
            let old_id = active.keyset_id.clone();
            let tranche_idx = active.tranche_index;

            active.transition_to_calculating_difficulty_retarget(retarget_height, new_difficulty)?;
            self.store.update(active).await?;

            // Bucket forward: add to per-tranche orphan bucket
            self.store
                .add_to_orphan_bucket_for_tranche(old_id.clone(), tranche_idx)
                .await?;

            // Create new active keyset for this tranche
            let new_keyset_id = self.rotate_cdk_keyset().await?;
            let new_lifecycle = KeysetLifecycle::new_active(new_keyset_id.clone(), tranche_idx);
            self.store.upsert(new_lifecycle).await?;

            debug!(
                old_keyset_id = %old_id,
                new_keyset_id = %new_keyset_id,
                tranche_index = tranche_idx,
                "Tranche rotated on retarget"
            );
        }

        Ok(())
    }

    /// Record a new chain tip from Sv2.
    ///
    /// This is called on each `SetNewPrevHash` forwarded from JDC.
    /// It triggers:
    /// 1. Orphan detection - check if any blocks we're tracking were orphaned
    /// 2. Confirmation checking - transition mature keysets to melting
    pub async fn record_chain_tip(
        &self,
        height: u64,
        prev_hash: [u8; 32],
    ) -> Result<(), ManagerError> {
        self.store.record_chain_tip(height, prev_hash).await?;

        // Check for orphaned blocks first
        self.check_for_orphans().await?;

        // Then check for keysets that may need state transitions
        self.check_confirmations(height).await?;

        Ok(())
    }

    /// Check if any blocks associated with Calculating keysets have been orphaned.
    ///
    /// For each keyset in Calculating state with a BlockFound trigger, query
    /// Bitcoin RPC to verify the block is still in the canonical chain.
    async fn check_for_orphans(&self) -> Result<(), ManagerError> {
        let Some(ref rpc) = self.bitcoin_rpc else {
            // No RPC client configured, skip orphan detection
            return Ok(());
        };

        let calculating = self.store.get_calculating().await;

        for lifecycle in calculating {
            if let KeysetState::Calculating {
                trigger: PayoutTrigger::BlockFound { block_hash, found_at_height, .. },
                ..
            } = &lifecycle.state
            {
                // Verify the block is still in the canonical chain by its hash.
                // Note: `found_at_height` is JDC's internal relative counter (starting at 0),
                // NOT the absolute Bitcoin block height, so we cannot use get_block_hash(height).
                match rpc.is_block_in_chain(block_hash) {
                    Ok(true) => {
                        // Block is confirmed in main chain — no action needed.
                        debug!(
                            keyset_id = %lifecycle.keyset_id,
                            found_at_height = found_at_height,
                            "Block confirmed in main chain"
                        );
                    }
                    Ok(false) => {
                        // Block is not in the main chain — orphaned!
                        warn!(
                            keyset_id = %lifecycle.keyset_id,
                            found_at_height = found_at_height,
                            expected_hash = %hex::encode(block_hash),
                            "Block orphaned - transitioning keyset to Orphaned state"
                        );
                        self.mark_orphaned(&lifecycle.keyset_id, *block_hash).await?;
                    }
                    Err(e) => {
                        // Log but don't fail - orphan detection is best-effort
                        warn!(
                            keyset_id = %lifecycle.keyset_id,
                            error = %e,
                            "Failed to check block status via RPC"
                        );
                    }
                }
            }
        }

        Ok(())
    }

    /// Check keysets in calculating state for sufficient confirmations.
    async fn check_confirmations(&self, current_height: u64) -> Result<(), ManagerError> {
        let calculating = self.store.get_calculating().await;

        for lifecycle in calculating {
            if let KeysetState::Calculating {
                trigger: PayoutTrigger::BlockFound { found_at_height, .. },
                ..
            } = &lifecycle.state
            {
                let confirmations = current_height.saturating_sub(*found_at_height);

                if confirmations >= self.config.coinbase_maturity_blocks {
                    info!(
                        keyset_id = %lifecycle.keyset_id,
                        confirmations = confirmations,
                        "Keyset reached maturity, ready for ratio calculation"
                    );

                    // Query coinbase value based on configuration priority:
                    // 1. Bitcoin RPC (if configured): Query actual coinbase value
                    //    - On success: use value
                    //    - On failure: skip transition, retry on next check (CRITICAL - do not fall back to mock!)
                    // 2. Mock value (if RPC not configured): Use mock_coinbase_sats for dev/testing
                    // 3. Neither configured: Skip transition, log error
                    let coinbase_sats = if let Some(rpc) = &self.bitcoin_rpc {
                        // Extract block hash from lifecycle trigger
                        let block_hash = match &lifecycle.state {
                            KeysetState::Calculating {
                                trigger: PayoutTrigger::BlockFound { block_hash, .. },
                                ..
                            } => block_hash,
                            _ => {
                                warn!(
                                    keyset_id = %lifecycle.keyset_id,
                                    "Keyset not in expected state for coinbase query"
                                );
                                continue;
                            }
                        };

                        // Query coinbase value via Bitcoin RPC
                        match rpc.get_coinbase_value(block_hash) {
                            Ok(value) => {
                                info!(
                                    keyset_id = %lifecycle.keyset_id,
                                    coinbase_sats = value,
                                    "Queried coinbase value from Bitcoin RPC"
                                );
                                Some(value)
                            }
                            Err(e) => {
                                // CRITICAL: If RPC is configured but fails, do NOT fall back to mock!
                                // This is a production failure mode - we must retry with real data.
                                error!(
                                    keyset_id = %lifecycle.keyset_id,
                                    error = %e,
                                    "Failed to query coinbase value from Bitcoin RPC - skipping transition, will retry on next check"
                                );
                                None
                            }
                        }
                    } else if let Some(mock_coinbase) = self.config.mock_coinbase_sats {
                        // Only use mock if RPC is NOT configured (dev/testing only)
                        info!(
                            keyset_id = %lifecycle.keyset_id,
                            mock_coinbase_sats = mock_coinbase,
                            "Using mock coinbase value for ratio calculation (dev/testing mode)"
                        );
                        Some(mock_coinbase)
                    } else {
                        error!(
                            keyset_id = %lifecycle.keyset_id,
                            "No Bitcoin RPC configured and no mock value - cannot calculate ratio"
                        );
                        None
                    };

                    if let Some(value) = coinbase_sats {
                        if let Err(e) = self.transition_to_melting(&lifecycle.keyset_id, value).await {
                            warn!(
                                keyset_id = %lifecycle.keyset_id,
                                error = %e,
                                "Failed to transition keyset to melting"
                            );
                        }
                    }
                }
            }
        }

        Ok(())
    }

    /// Transition a keyset from calculating to melting with the given payout amount.
    /// Called after coinbase query or for LN payments.
    pub async fn transition_to_melting(
        &self,
        keyset_id: &KeysetId,
        payout_sats: u64,
    ) -> Result<(), ManagerError> {
        let mut lifecycle = self
            .store
            .get(keyset_id)
            .await
            .ok_or_else(|| ManagerError::KeysetNotFound(keyset_id.clone()))?;

        // Get orphan bucket - these keysets will share this payout
        let orphan_bucket = self.store.get_orphan_bucket().await;
        let mut total_ehash = lifecycle.total_issued_ehash;
        let mut bucketed_keysets = Vec::new();

        // Add orphaned keysets' ehash to total
        for orphan_id in &orphan_bucket {
            if let Some(orphan) = self.store.get(orphan_id).await {
                total_ehash += orphan.total_issued_ehash;
                bucketed_keysets.push(orphan_id.clone());
            }
        }

        // Calculate ratio
        let (ratio, available_sats) = self.config.calculate_ratio(payout_sats, total_ehash);

        // Get current chain tip height for block-based expiry
        let current_height = self
            .latest_chain_tip()
            .await
            .map(|(h, _)| h)
            .unwrap_or(0);

        info!(
            keyset_id = %keyset_id,
            payout_sats = payout_sats,
            total_ehash = total_ehash,
            ratio = ratio,
            available_sats = available_sats,
            bucketed_count = bucketed_keysets.len(),
            entered_at_height = current_height,
            "Transitioning to Melting"
        );

        // Transition main keyset
        lifecycle.transition_to_melting(
            ratio,
            available_sats,
            total_ehash,
            self.config.default_min_melt_sats,
            bucketed_keysets.clone(),
            current_height,
        )?;
        self.store.update(lifecycle).await?;

        // Transition orphaned keysets too
        for orphan_id in &bucketed_keysets {
            if let Some(mut orphan) = self.store.get(orphan_id).await {
                orphan.transition_to_melting(
                    ratio,
                    available_sats,
                    total_ehash,
                    self.config.default_min_melt_sats,
                    bucketed_keysets.clone(),
                    current_height,
                )?;
                self.store.update(orphan).await?;
            }
        }

        // Clear orphan bucket
        self.store.clear_orphan_bucket().await?;

        Ok(())
    }

    /// Mark a keyset as orphaned (its block was orphaned).
    pub async fn mark_orphaned(
        &self,
        keyset_id: &KeysetId,
        block_hash: [u8; 32],
    ) -> Result<(), ManagerError> {
        let mut lifecycle = self
            .store
            .get(keyset_id)
            .await
            .ok_or_else(|| ManagerError::KeysetNotFound(keyset_id.clone()))?;

        lifecycle.transition_to_orphaned(block_hash)?;
        self.store.update(lifecycle).await?;

        // Add to orphan bucket
        self.store.add_to_orphan_bucket(keyset_id.clone()).await?;

        warn!(
            keyset_id = %keyset_id,
            block_hash = %hex::encode(block_hash),
            "Keyset marked as orphaned"
        );

        Ok(())
    }

    /// Check for expired keysets and transition them.
    /// Expiry is block-height-based: keysets expire after `melting_expiry_blocks`
    /// blocks have passed since they entered the Melting state.
    pub async fn check_expiry(&self) -> Result<Vec<KeysetId>, ManagerError> {
        let current_height = self
            .latest_chain_tip()
            .await
            .map(|(h, _)| h)
            .unwrap_or(0);

        let melting = self.store.get_melting().await;
        let mut expired = Vec::new();

        for mut lifecycle in melting {
            if let KeysetState::Melting { entered_at_height, .. } = &lifecycle.state {
                let blocks_elapsed = current_height.saturating_sub(*entered_at_height);

                if blocks_elapsed >= self.config.melting_expiry_blocks {
                    info!(
                        keyset_id = %lifecycle.keyset_id,
                        blocks_elapsed = blocks_elapsed,
                        entered_at_height = entered_at_height,
                        current_height = current_height,
                        "Keyset melting period expired (block-based)"
                    );

                    lifecycle.transition_to_expired()?;
                    self.store.update(lifecycle.clone()).await?;
                    expired.push(lifecycle.keyset_id.clone());

                    // Log forfeited amounts
                    if let KeysetState::Expired {
                        unredeemed_ehash,
                        unredeemed_sats,
                        ..
                    } = &lifecycle.state
                    {
                        warn!(
                            keyset_id = %lifecycle.keyset_id,
                            unredeemed_ehash = unredeemed_ehash,
                            unredeemed_sats = unredeemed_sats,
                            "Tokens forfeited due to expiry"
                        );
                    }
                }
            }
        }

        Ok(expired)
    }

    /// Record a redemption (melt) for a keyset.
    pub async fn record_redemption(
        &self,
        keyset_id: &KeysetId,
        ehash_amount: u64,
        sat_amount: u64,
    ) -> Result<(), ManagerError> {
        let mut lifecycle = self
            .store
            .get(keyset_id)
            .await
            .ok_or_else(|| ManagerError::KeysetNotFound(keyset_id.clone()))?;

        lifecycle.record_redemption(ehash_amount, sat_amount)?;
        self.store.update(lifecycle).await?;

        debug!(
            keyset_id = %keyset_id,
            ehash_amount = ehash_amount,
            sat_amount = sat_amount,
            "Recorded redemption"
        );

        Ok(())
    }

    /// Atomically try to reserve liquidity for a melt. Returns true if successful.
    /// This prevents the TOCTOU race between checking remaining_sats and recording.
    pub async fn try_record_redemption(
        &self,
        keyset_id: &KeysetId,
        ehash_amount: u64,
        sat_amount: u64,
    ) -> Result<bool, ManagerError> {
        let reserved = self
            .store
            .try_record_redemption(keyset_id, ehash_amount, sat_amount)
            .await?;

        if reserved {
            debug!(
                keyset_id = %keyset_id,
                ehash_amount = ehash_amount,
                sat_amount = sat_amount,
                "Atomically reserved liquidity for melt"
            );
        }

        Ok(reserved)
    }

    /// Roll back a previously reserved redemption when LN payment fails.
    pub async fn rollback_redemption(
        &self,
        keyset_id: &KeysetId,
        ehash_amount: u64,
        sat_amount: u64,
    ) -> Result<(), ManagerError> {
        self.store
            .rollback_redemption(keyset_id, ehash_amount, sat_amount)
            .await?;

        warn!(
            keyset_id = %keyset_id,
            ehash_amount = ehash_amount,
            sat_amount = sat_amount,
            "Rolled back reserved liquidity after LN payment failure"
        );

        Ok(())
    }

    /// Get keyset info for melt validation.
    pub async fn get_melt_info(
        &self,
        keyset_id: &KeysetId,
    ) -> Result<Option<MeltInfo>, ManagerError> {
        let lifecycle = match self.store.get(keyset_id).await {
            Some(l) => l,
            None => return Ok(None),
        };

        match &lifecycle.state {
            KeysetState::Melting {
                ehash_to_sat_ratio,
                min_melt_sats,
                available_sats,
                paid_out_sats,
                entered_at_height,
                ..
            } => {
                let remaining_sats = available_sats.saturating_sub(*paid_out_sats);
                let expires_at_height = entered_at_height + self.config.melting_expiry_blocks;

                Ok(Some(MeltInfo {
                    keyset_id: keyset_id.clone(),
                    ehash_to_sat_ratio: *ehash_to_sat_ratio,
                    min_melt_sats: *min_melt_sats,
                    remaining_sats,
                    expires_at_height,
                }))
            }
            _ => Ok(None),
        }
    }

    /// Rotate the CDK keyset using the injected callback.
    async fn rotate_cdk_keyset(&self) -> Result<KeysetId, ManagerError> {
        let callback = self.rotate_callback.read().await;
        let callback = callback
            .as_ref()
            .ok_or(ManagerError::RotateCallbackNotSet)?;

        callback()
            .await
            .map_err(|e| ManagerError::RotateFailed(e))
    }

    /// Returns the most recently recorded chain tip as (height, prev_hash).
    /// Returns None if no chain tip has been recorded yet.
    pub async fn latest_chain_tip(&self) -> Option<(u64, [u8; 32])> {
        self.store.latest_chain_tip().await.ok().flatten()
    }

    /// Run periodic maintenance tasks.
    /// Should be called from a background task.
    pub async fn run_maintenance(&self) -> Result<MaintenanceReport, ManagerError> {
        let mut report = MaintenanceReport::default();

        // Check for expired keysets
        let expired = self.check_expiry().await?;
        report.expired_keysets = expired.len();

        // Re-check confirmations and orphan status using the latest stored chain tip.
        // This ensures lifecycle transitions advance even when no new ChainTipUpdate
        // has arrived (e.g., JDC-to-bitcoind IPC connection temporarily broken).
        if let Some((height, _)) = self.latest_chain_tip().await {
            self.check_for_orphans().await?;
            if let Err(e) = self.check_confirmations(height).await {
                warn!(error = %e, "Maintenance: check_confirmations failed");
            }
        }

        // Prune old chain tips (keep last 200 blocks)
        let pruned = self.store.prune_chain_tips(200).await?;
        report.pruned_chain_tips = pruned;

        if report.expired_keysets > 0 || report.pruned_chain_tips > 0 {
            info!(
                expired = report.expired_keysets,
                pruned = report.pruned_chain_tips,
                "Maintenance complete"
            );
        }

        Ok(report)
    }
}

/// Information needed for melt validation.
#[derive(Debug, Clone)]
pub struct MeltInfo {
    pub keyset_id: KeysetId,
    pub ehash_to_sat_ratio: f64,
    pub min_melt_sats: u64,
    pub remaining_sats: u64,
    pub expires_at_height: u64,
}

/// Report from maintenance task.
#[derive(Debug, Default)]
pub struct MaintenanceReport {
    pub expired_keysets: usize,
    pub pruned_chain_tips: usize,
}

/// Errors from the lifecycle manager.
#[derive(Debug, thiserror::Error)]
pub enum ManagerError {
    #[error("No active keyset")]
    NoActiveKeyset,

    #[error("Keyset not found: {0}")]
    KeysetNotFound(KeysetId),

    #[error("Store error: {0}")]
    Store(#[from] StoreError),

    #[error("State transition error: {0}")]
    StateTransition(#[from] StateTransitionError),

    #[error("Rotate callback not set")]
    RotateCallbackNotSet,

    #[error("CDK keyset rotation failed: {0}")]
    RotateFailed(String),

    #[error("Bitcoin RPC error: {0}")]
    BitcoinRpc(#[from] BitcoinRpcError),
}

fn current_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("Time went backwards")
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> KeysetLifecycleConfig {
        KeysetLifecycleConfig {
            coinbase_maturity_blocks: 100,
            melting_expiry_blocks: 10, // 10 blocks for testing
            ln_liquidity_threshold_sats: 100_000,
            mint_fee_percent: 2.0,
            default_min_melt_sats: 1000,
            state_check_interval_secs: 1,
            mock_coinbase_sats: None,
        }
    }

    fn single_tranche() -> Vec<TrancheConfig> {
        vec![TrancheConfig { floor: 0.0, ceiling: 10.0, base_reward: 100, weight: 1 }]
    }

    async fn test_manager() -> KeysetLifecycleManager {
        let store = Arc::new(KeysetStore::new_in_memory());
        KeysetLifecycleManager::new(test_config(), store, single_tranche())
    }

    async fn test_manager_multi_tranche() -> KeysetLifecycleManager {
        use std::sync::atomic::{AtomicU64, Ordering};
        let store = Arc::new(KeysetStore::new_in_memory());
        let manager = KeysetLifecycleManager::new(test_config(), store, crate::config::default_tranches());
        let counter = Arc::new(AtomicU64::new(100));
        let rotate_cb: RotateCallback = Box::new(move || {
            let counter = Arc::clone(&counter);
            Box::pin(async move {
                let n = counter.fetch_add(1, Ordering::SeqCst);
                Ok(format!("keyset_rotated_{n}"))
            })
        });
        manager.set_rotate_callback(rotate_cb).await;
        manager
    }

    #[tokio::test]
    async fn test_initialize_active_keysets_single_tranche() {
        let manager = test_manager().await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();

        let active = manager.store.get_active().await;
        assert!(active.is_some());
        assert_eq!(active.unwrap().keyset_id, "keyset1");
    }

    #[tokio::test]
    async fn test_initialize_active_keysets_multi_tranche() {
        let manager = test_manager_multi_tranche().await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();

        let all_active = manager.store.get_all_active().await;
        assert_eq!(all_active.len(), 5, "Should have one active keyset per tranche");
        assert_eq!(all_active[0].keyset_id, "keyset1");
        assert_eq!(all_active[0].tranche_index, 0);
        for (i, lc) in all_active.iter().enumerate() {
            assert_eq!(lc.tranche_index, i);
        }
    }

    #[tokio::test]
    async fn test_record_issued() {
        let manager = test_manager().await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();

        let total = manager.record_issued(1000).await.unwrap();
        assert_eq!(total, 1000);

        let total = manager.record_issued(500).await.unwrap();
        assert_eq!(total, 1500);
    }

    #[tokio::test]
    async fn test_record_issued_no_active() {
        let manager = test_manager().await;
        let result = manager.record_issued(1000).await;
        assert!(matches!(result, Err(ManagerError::NoActiveKeyset)));
    }

    #[tokio::test]
    async fn test_ln_payment_zero_amount_ignored() {
        let manager = test_manager().await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();

        // Zero-amount payment should be ignored
        let result = manager.handle_ln_payment([0x42; 32], 0).await.unwrap();
        assert!(result.is_none());

        // Active keyset unchanged
        let active = manager.store.get_active().await.unwrap();
        assert_eq!(active.keyset_id, "keyset1");
        assert!(active.state.is_active());
    }

    #[tokio::test]
    async fn test_get_melt_info_not_melting() {
        let manager = test_manager().await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();

        let info = manager
            .get_melt_info(&"keyset1".to_string())
            .await
            .unwrap();
        assert!(info.is_none());
    }

    #[tokio::test]
    async fn test_transition_to_melting() {
        let manager = test_manager().await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();

        // Record some issued tokens
        manager.record_issued(1_000_000).await.unwrap();

        // Manually transition to calculating (simulating block found without callback)
        let mut lifecycle = manager.store.get(&"keyset1".to_string()).await.unwrap();
        lifecycle
            .transition_to_calculating_block([0x42; 32], [0x41; 32], 100)
            .unwrap();
        manager.store.update(lifecycle).await.unwrap();

        // Now transition to melting
        manager
            .transition_to_melting(&"keyset1".to_string(), 1_000_000)
            .await
            .unwrap();

        let lifecycle = manager.store.get(&"keyset1".to_string()).await.unwrap();
        assert!(lifecycle.state.is_melting());

        let info = manager
            .get_melt_info(&"keyset1".to_string())
            .await
            .unwrap()
            .unwrap();

        // 2% fee: 980k sats available
        assert_eq!(info.remaining_sats, 980_000);
        // 980k / 1M = 0.98 ratio
        assert!((info.ehash_to_sat_ratio - 0.98).abs() < 0.001);
    }

    #[tokio::test]
    async fn test_orphan_bucketing() {
        let manager = test_manager().await;

        // Create keyset1 and transition to calculating
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();
        manager.record_issued(500_000).await.unwrap();

        let mut lifecycle1 = manager.store.get(&"keyset1".to_string()).await.unwrap();
        lifecycle1
            .transition_to_calculating_block([0x42; 32], [0x41; 32], 100)
            .unwrap();
        manager.store.update(lifecycle1).await.unwrap();

        // Mark as orphaned
        manager
            .mark_orphaned(&"keyset1".to_string(), [0x42; 32])
            .await
            .unwrap();

        // Create keyset2 (would be done by rotation in real scenario)
        let lifecycle2 = KeysetLifecycle::new_active("keyset2".to_string(), 0);
        manager.store.upsert(lifecycle2).await.unwrap();
        manager.record_issued(500_000).await.unwrap();

        // Transition keyset2 to calculating
        let mut lifecycle2 = manager.store.get(&"keyset2".to_string()).await.unwrap();
        lifecycle2
            .transition_to_calculating_block([0x43; 32], [0x42; 32], 101)
            .unwrap();
        manager.store.update(lifecycle2).await.unwrap();

        // Transition keyset2 to melting - should include orphaned keyset1
        manager
            .transition_to_melting(&"keyset2".to_string(), 1_000_000)
            .await
            .unwrap();

        // Both keysets should be in melting
        let lifecycle1 = manager.store.get(&"keyset1".to_string()).await.unwrap();
        let lifecycle2 = manager.store.get(&"keyset2".to_string()).await.unwrap();

        assert!(lifecycle1.state.is_melting());
        assert!(lifecycle2.state.is_melting());

        // Total ehash should be combined (500k + 500k = 1M)
        // Ratio: 980k sats / 1M ehash = 0.98
        if let KeysetState::Melting { total_ehash, .. } = &lifecycle2.state {
            assert_eq!(*total_ehash, 1_000_000);
        }
    }

    // Helper: put a keyset into Calculating state with a BlockFound trigger
    async fn setup_calculating(manager: &KeysetLifecycleManager, id: &str, block_hash: [u8; 32], height: u64, ehash: u64) {
        manager.initialize_active_keysets(id.to_string()).await.unwrap();
        manager.record_issued(ehash).await.unwrap();
        let mut lc = manager.store.get(&id.to_string()).await.unwrap();
        lc.transition_to_calculating_block(block_hash, [0x00; 32], height).unwrap();
        manager.store.update(lc).await.unwrap();
    }

    #[tokio::test]
    async fn test_chained_orphans_combined_in_melt() {
        // Two orphaned keysets + one normal calculating keyset all melt together
        let manager = test_manager().await;

        setup_calculating(&manager, "keyset1", [0x11; 32], 100, 300_000).await;
        manager.mark_orphaned(&"keyset1".to_string(), [0x11; 32]).await.unwrap();

        // keyset2 must be manually upserted since rotation isn't called
        let lc2 = KeysetLifecycle::new_active("keyset2".to_string(), 0);
        manager.store.upsert(lc2).await.unwrap();
        manager.record_issued(400_000).await.unwrap();
        let mut lc2 = manager.store.get(&"keyset2".to_string()).await.unwrap();
        lc2.transition_to_calculating_block([0x22; 32], [0x00; 32], 101).unwrap();
        manager.store.update(lc2).await.unwrap();
        manager.mark_orphaned(&"keyset2".to_string(), [0x22; 32]).await.unwrap();

        // keyset3 is the one that reaches maturity and triggers the melt
        let lc3 = KeysetLifecycle::new_active("keyset3".to_string(), 0);
        manager.store.upsert(lc3).await.unwrap();
        manager.record_issued(300_000).await.unwrap();
        let mut lc3 = manager.store.get(&"keyset3".to_string()).await.unwrap();
        lc3.transition_to_calculating_block([0x33; 32], [0x00; 32], 102).unwrap();
        manager.store.update(lc3).await.unwrap();

        manager.transition_to_melting(&"keyset3".to_string(), 1_000_000).await.unwrap();

        // All three should be Melting with combined total_ehash (300k + 400k + 300k = 1M)
        for id in &["keyset1", "keyset2", "keyset3"] {
            let lc = manager.store.get(&id.to_string()).await.unwrap();
            assert!(lc.state.is_melting(), "{id} should be Melting");
            if let KeysetState::Melting { total_ehash, .. } = &lc.state {
                assert_eq!(*total_ehash, 1_000_000, "{id} total_ehash should be 1M");
            }
        }

        // Orphan bucket should be cleared
        assert!(manager.store.get_orphan_bucket().await.is_empty());
    }

    #[tokio::test]
    async fn test_orphan_bucket_cleared_after_melt() {
        let manager = test_manager().await;

        setup_calculating(&manager, "keyset1", [0x42; 32], 100, 500_000).await;
        manager.mark_orphaned(&"keyset1".to_string(), [0x42; 32]).await.unwrap();

        assert_eq!(manager.store.get_orphan_bucket().await.len(), 1);

        let lc2 = KeysetLifecycle::new_active("keyset2".to_string(), 0);
        manager.store.upsert(lc2).await.unwrap();
        manager.record_issued(500_000).await.unwrap();
        let mut lc2 = manager.store.get(&"keyset2".to_string()).await.unwrap();
        lc2.transition_to_calculating_block([0x43; 32], [0x00; 32], 101).unwrap();
        manager.store.update(lc2).await.unwrap();

        manager.transition_to_melting(&"keyset2".to_string(), 1_000_000).await.unwrap();

        assert!(manager.store.get_orphan_bucket().await.is_empty(), "Bucket must be empty after melt");
    }

    #[tokio::test]
    async fn test_mark_orphaned_wrong_state_fails() {
        let manager = test_manager().await;
        manager.initialize_active_keysets("keyset1".to_string()).await.unwrap();

        // Active keyset (not Calculating) cannot be orphaned
        let result = manager.mark_orphaned(&"keyset1".to_string(), [0x42; 32]).await;
        assert!(result.is_err(), "Should fail to orphan a non-Calculating keyset");
    }

    #[tokio::test]
    async fn test_auto_transition_with_mock_coinbase() {
        // Create manager with mock coinbase value
        let config = KeysetLifecycleConfig {
            coinbase_maturity_blocks: 5, // Short for testing
            melting_expiry_blocks: 10,
            ln_liquidity_threshold_sats: 100_000,
            mint_fee_percent: 2.0,
            default_min_melt_sats: 1000,
            state_check_interval_secs: 1,
            mock_coinbase_sats: Some(1_000_000), // 1M sats mock coinbase
        };
        let store = Arc::new(KeysetStore::new_in_memory());
        let manager = KeysetLifecycleManager::new(config, store, single_tranche());

        // Initialize and record some issued tokens
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();
        manager.record_issued(500_000).await.unwrap();

        // Manually transition to calculating (simulating block found)
        let mut lifecycle = manager.store.get(&"keyset1".to_string()).await.unwrap();
        lifecycle
            .transition_to_calculating_block([0x42; 32], [0x41; 32], 100)
            .unwrap();
        manager.store.update(lifecycle).await.unwrap();

        // Record chain tip at height 105 (5 confirmations = maturity)
        manager.record_chain_tip(105, [0x50; 32]).await.unwrap();

        // Keyset should have auto-transitioned to melting
        let lifecycle = manager.store.get(&"keyset1".to_string()).await.unwrap();
        assert!(lifecycle.state.is_melting(), "Expected keyset to be in Melting state");

        // Check the melt info
        let melt_info = manager
            .get_melt_info(&"keyset1".to_string())
            .await
            .unwrap()
            .unwrap();

        // 2% fee on 1M sats = 980k available
        assert_eq!(melt_info.remaining_sats, 980_000);
        // Ratio: 980k / 500k = 1.96 sats per ehash
        assert!((melt_info.ehash_to_sat_ratio - 1.96).abs() < 0.001);
    }
}
