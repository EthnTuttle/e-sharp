//! Keyset lifecycle manager - coordinates state transitions.

use super::config::KeysetLifecycleConfig;
use super::state::{KeysetId, KeysetLifecycle, KeysetState, PayoutTrigger, StateTransitionError};
use super::store::{ExpireOutcome, KeysetStore, MeltRedemption, MeltReserveOutcome, StoreError};
use crate::bitcoin::{BitcoinNode, BitcoinRpcClient, BitcoinRpcError, BlockPosition, ChainTipInfo};
use crate::config::TrancheConfig;
use ehash_sv2::HEIGHT_UNKNOWN;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};
use tracing::{debug, error, info, warn};

/// Bitcoin's difficulty adjustment interval, in blocks.
pub const RETARGET_INTERVAL: u64 = 2016;

/// Largest forward height jump accepted from a chain tip update.
///
/// Sized to absorb a long mint outage (~2 weeks of blocks) while still catching
/// a switch between incompatible height spaces, which would be six orders of
/// magnitude larger. See [`KeysetLifecycleManager::is_plausible_height`].
pub const MAX_PLAUSIBLE_HEIGHT_JUMP: u64 = 2016;

/// Convert a compact target (nBits) to a difficulty, relative to difficulty-1.
///
/// Recorded on the retarget trigger for operator visibility; nothing in the
/// payout math depends on it. Returns 0.0 for a target that decodes to zero
/// (an invalid nBits), which cannot be divided by.
fn difficulty_from_n_bits(n_bits: u32) -> f64 {
    let target = bitcoin::Target::from_compact(bitcoin::CompactTarget::from_consensus(n_bits));
    if target == bitcoin::Target::ZERO {
        return 0.0;
    }
    target.difficulty_float()
}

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
    /// Signed supply per keyset, the payout basis (injected dependency).
    /// Without one, payouts fall back to the share-time credit.
    supply_source: RwLock<Option<Arc<dyn SupplySource>>>,
    /// Bitcoin RPC client for orphan detection and chain-tip polling (optional).
    ///
    /// `Arc` because `bitcoincore_rpc` is a *blocking* client: every call has to be
    /// handed to [`tokio::task::spawn_blocking`], which needs an owned `'static`
    /// handle. See [`Self::rpc_call`].
    ///
    /// When present, the node is the authority for block heights and
    /// confirmations: a found block's height, its maturity and the expiry clock
    /// all come from it rather than from recorded tips.
    bitcoin_rpc: Option<Arc<dyn BitcoinNode>>,
    /// Serializes issuance against rotation and payout.
    ///
    /// Share ingestion and block/LN/retarget handling run on separate tasks.
    /// Without this lock a share could be credited to a keyset after its
    /// cohort was snapshotted for rotation (or payout), so its issuance would
    /// land on neither the old cohort's payout nor the new cohort. Holding it
    /// makes every credit land wholly on the cohort that was Active at the
    /// time, and makes the rotation itself atomic: there is never a moment
    /// where a tranche has no Active keyset to credit.
    ///
    /// Never held across a Bitcoin RPC call (those run on `spawn_blocking`
    /// and can take seconds), or share ingestion would stall behind them.
    rotation_lock: Mutex<()>,
}

/// Callback type for rotating CDK keysets.
///
/// Takes the tranche index and rotates that tranche's unit
/// (`ehash-t{index}`), returning the new keyset ID.
pub type RotateCallback = Box<
    dyn Fn(usize) -> futures::future::BoxFuture<'static, Result<KeysetId, String>> + Send + Sync,
>;

/// Outstanding signed supply per keyset: what CDK signed on it minus what
/// was spent from it (`total_issued - total_redeemed`).
///
/// This is the payout basis. Share-time credit (`total_issued_ehash`) can
/// differ from what was signed on a keyset: a quote credited in one cohort
/// may be minted on the next keyset of the same unit. Paying on signed
/// supply means every token in circulation is backed by its own keyset's
/// slice, and quotes that were never minted do not dilute a cohort.
#[async_trait::async_trait]
pub trait SupplySource: Send + Sync {
    /// Outstanding supply of each of `keyset_ids`. Unknown keysets map to 0.
    async fn outstanding(&self, keyset_ids: &[KeysetId]) -> Result<HashMap<KeysetId, u64>, String>;
}

/// Meta key recording that the one-shot legacy unit migration has run.
pub const LEGACY_MIGRATION_FLAG: &str = "legacy_units_migrated";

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
            supply_source: RwLock::new(None),
            bitcoin_rpc: None,
            rotation_lock: Mutex::new(()),
        }
    }

    /// Create a new lifecycle manager with Bitcoin RPC client.
    pub fn with_bitcoin_rpc(
        config: KeysetLifecycleConfig,
        store: Arc<KeysetStore>,
        tranches: Vec<TrancheConfig>,
        bitcoin_rpc: BitcoinRpcClient,
    ) -> Self {
        Self::with_bitcoin_node(config, store, tranches, Arc::new(bitcoin_rpc))
    }

    /// Create a new lifecycle manager backed by any [`BitcoinNode`].
    pub fn with_bitcoin_node(
        config: KeysetLifecycleConfig,
        store: Arc<KeysetStore>,
        tranches: Vec<TrancheConfig>,
        node: Arc<dyn BitcoinNode>,
    ) -> Self {
        Self {
            config,
            tranches,
            store,
            rotate_callback: Arc::new(RwLock::new(None)),
            supply_source: RwLock::new(None),
            bitcoin_rpc: Some(node),
            rotation_lock: Mutex::new(()),
        }
    }

    /// Whether a Bitcoin RPC client is available for chain-tip polling and
    /// orphan detection.
    pub fn has_bitcoin_rpc(&self) -> bool {
        self.bitcoin_rpc.is_some()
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

    /// Set the source of signed supply used as the payout basis.
    pub async fn set_supply_source(&self, source: Arc<dyn SupplySource>) {
        *self.supply_source.write().await = Some(source);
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
    pub async fn initialize_active_keysets(
        &self,
        first_keyset_id: KeysetId,
    ) -> Result<(), ManagerError> {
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
                self.rotate_cdk_keyset(tranche_idx).await?
            };

            let lifecycle = KeysetLifecycle::new_active(keyset_id.clone(), tranche_idx);
            self.store.upsert(lifecycle).await?;

            info!(keyset_id = %keyset_id, tranche_index = tranche_idx, "Initialized active keyset lifecycle for tranche");
        }

        Ok(())
    }

    /// Record ehash tokens issued against the active keyset for a specific tranche.
    ///
    /// Returns the keyset that was credited and its new issuance total. The
    /// tokens for this issuance must be signed on that keyset and no other:
    /// its payout slice is sized by exactly this issuance.
    pub async fn record_issued_for_tranche(
        &self,
        tranche_index: usize,
        amount: u64,
    ) -> Result<(KeysetId, u64), ManagerError> {
        let _guard = self.rotation_lock.lock().await;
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

        Ok((active.keyset_id, total))
    }

    /// Record ehash issued to several tranches with one rotation-lock hold and
    /// one store transaction.
    ///
    /// Credits are aggregated by the keyset that is Active for each tranche at
    /// the time the lock is acquired, so a batch can never straddle two
    /// cohorts. Returns the new issuance total for each credited keyset.
    pub async fn record_issued_batch_for_tranches(
        &self,
        credits: &[(usize, u64)],
    ) -> Result<HashMap<KeysetId, u64>, ManagerError> {
        if credits.is_empty() {
            return Ok(HashMap::new());
        }

        let _guard = self.rotation_lock.lock().await;

        let mut active_by_tranche: HashMap<usize, KeysetId> = HashMap::new();
        for lifecycle in self.store.get_all_active().await {
            active_by_tranche
                .entry(lifecycle.tranche_index)
                .or_insert(lifecycle.keyset_id);
        }

        let mut increments: HashMap<KeysetId, u64> = HashMap::new();
        for (tranche_index, amount) in credits {
            let keyset_id = active_by_tranche
                .get(tranche_index)
                .ok_or(ManagerError::NoActiveKeyset)?;
            *increments.entry(keyset_id.clone()).or_default() += amount;
        }

        let increments: Vec<(KeysetId, u64)> = increments.into_iter().collect();
        let totals = self.store.record_issued_batch(&increments).await?;

        for (keyset_id, total) in &totals {
            debug!(
                keyset_id = %keyset_id,
                total = total,
                credits = credits.len(),
                "Recorded batched issued ehash"
            );
        }

        Ok(totals)
    }

    /// Record ehash tokens issued against the first active keyset (backward compat).
    pub async fn record_issued(&self, amount: u64) -> Result<u64, ManagerError> {
        let _guard = self.rotation_lock.lock().await;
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

        // Held for the whole rotation, so the snapshot below is current and no
        // share is credited to a keyset between its snapshot and its transition.
        let _guard = self.rotation_lock.lock().await;
        let actives = self.cohort().await;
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

            let new_keyset_id = self.rotate_cdk_keyset(tranche_idx).await?;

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
    /// The payment is a **single** sat pool shared by all rotating tranche keysets,
    /// so melting is a single `distribute_payout` call after the whole cohort has
    /// moved to Calculating — not one call per keyset.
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

        // Read before taking the lock: it may be an RPC call. The payment is
        // not redelivered, so a node that cannot be reached falls back to the
        // recorded tip (which the node poll keeps within one poll interval)
        // rather than dropping the payout.
        let entered_at_height = match self.payout_height().await {
            Ok(height) => height,
            Err(e) => {
                let recorded = self.latest_chain_tip().await.map(|(h, _)| h).unwrap_or(0);
                warn!(
                    error = %e,
                    recorded_height = recorded,
                    "Could not read the node's height for the LN payout — \
                     starting the melt window at the recorded tip"
                );
                recorded
            }
        };
        let _guard = self.rotation_lock.lock().await;
        let actives = self.cohort().await;
        if actives.is_empty() {
            return Err(ManagerError::NoActiveKeyset);
        }

        // The pool is paid out right after the rotation, so read the supply
        // of every claimant first: a failed read then aborts before any state
        // has moved. CDK stops signing on a keyset once it rotates, so the
        // cohort's supply cannot grow after this point.
        let mut claimant_ids: Vec<KeysetId> =
            actives.iter().map(|lc| lc.keyset_id.clone()).collect();
        claimant_ids.extend(self.store.get_orphan_bucket().await);
        let supplies = self.read_supplies(&claimant_ids).await?;

        let mut first_new_id = None;
        let mut rotated_ids = Vec::with_capacity(actives.len());

        for mut active in actives {
            let old_keyset_id = active.keyset_id.clone();
            let tranche_idx = active.tranche_index;

            active.transition_to_calculating_ln(payment_hash, amount_sats)?;
            self.store.update(active).await?;
            rotated_ids.push(old_keyset_id.clone());

            info!(
                keyset_id = %old_keyset_id,
                tranche_index = tranche_idx,
                "Transitioned keyset to Calculating (LN payment)"
            );

            let new_keyset_id = self.rotate_cdk_keyset(tranche_idx).await?;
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

        // The LN amount is known up front, so the cohort melts immediately —
        // one pool, split across the whole cohort plus any bucketed keysets.
        self.distribute_payout_locked(&rotated_ids, amount_sats, Some(supplies), entered_at_height)
            .await?;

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
    ///
    /// A retargeted keyset ends up in two places at once: Calculating state (with a
    /// `DifficultyRetarget` trigger) and the orphan bucket. That is deliberate, and
    /// the two do not double-count. `check_confirmations` only matures `BlockFound`
    /// triggers, so it never picks this keyset up directly; the bucket is its only
    /// route to a payout. And [`Self::distribute_payout`] dedups its claimant list,
    /// so even if a retargeted keyset were also named in a trigger cohort it would
    /// receive exactly one slice.
    ///
    /// Called from [`Self::detect_and_handle_retarget`], which owns the detection
    /// guards; call this directly only to force a rotation.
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

        let _guard = self.rotation_lock.lock().await;
        let actives = self.cohort().await;
        if actives.is_empty() {
            return Err(ManagerError::NoActiveKeyset);
        }
        let ids: Vec<KeysetId> = actives.iter().map(|lc| lc.keyset_id.clone()).collect();
        let supplies = self.read_supplies(&ids).await?;

        for mut active in actives {
            let old_id = active.keyset_id.clone();
            let tranche_idx = active.tranche_index;

            // A keyset with nothing credited and nothing signed has no shares to
            // protect from commingling. Rotating it would strand an empty keyset
            // in the bucket and burn a CDK rotation, so leave it Active across
            // the boundary.
            let outstanding = supplies.get(&old_id).copied().unwrap_or(0);
            if active.total_issued_ehash == 0 && outstanding == 0 {
                debug!(
                    keyset_id = %old_id,
                    tranche_index = tranche_idx,
                    "Keyset credited and signed nothing this epoch — leaving Active across retarget"
                );
                continue;
            }

            active
                .transition_to_calculating_difficulty_retarget(retarget_height, new_difficulty)?;
            self.store.update(active).await?;

            // Bucket forward: add to per-tranche orphan bucket
            self.store
                .add_to_orphan_bucket_for_tranche(old_id.clone(), tranche_idx)
                .await?;

            // Create new active keyset for this tranche
            let new_keyset_id = self.rotate_cdk_keyset(tranche_idx).await?;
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
    /// 1. Difficulty-retarget detection - rotate keysets at epoch boundaries
    /// 2. Orphan detection - check if any blocks we're tracking were orphaned
    /// 3. Confirmation checking - transition mature keysets to melting
    ///
    /// `n_bits` is the tip's compact target, or `None` if the sender did not
    /// supply one (older JDC builds, or an RPC path that could not read it).
    /// A tip with height [`ehash_sv2::HEIGHT_UNKNOWN`] is recorded but drives no
    /// height-based logic — see [`Self::is_plausible_height`].
    pub async fn record_chain_tip(
        &self,
        height: u64,
        prev_hash: [u8; 32],
        n_bits: Option<u32>,
    ) -> Result<(), ManagerError> {
        self.record_tip(height, prev_hash, n_bits, false).await
    }

    /// [`Self::record_chain_tip`], with `from_node` set for the mint's own
    /// node. The node's best tip is authoritative: any recorded tip above it
    /// is from a branch the node has left (or was claimed by a peer ahead of
    /// it) and is deleted, so the current height follows the node down after
    /// a reorg. It also skips [`Self::is_plausible_height`], so recorded tips
    /// that fell far behind (a long outage) are brought back to the node's
    /// height instead of staying stale for good.
    ///
    /// Peer tips are unauthenticated. With a node configured they are only
    /// upserted and can never lower the recorded height: letting a peer claim
    /// a fork far below the tip would otherwise truncate the table to any
    /// height it likes. Without a node (dev and tests) the peer is the only
    /// source, and a tip that contradicts the hash already recorded at its
    /// height prunes the rows above it; a lower peer tip that matches is
    /// just late.
    async fn record_tip(
        &self,
        height: u64,
        prev_hash: [u8; 32],
        n_bits: Option<u32>,
        from_node: bool,
    ) -> Result<(), ManagerError> {
        if height == HEIGHT_UNKNOWN {
            // Without an absolute height, confirmation counts and expiry windows
            // would both be nonsense. Note the gap and do nothing else.
            warn!(
                prev_hash = %hex::encode(prev_hash),
                "Chain tip has no absolute height — skipping lifecycle checks"
            );
            return Ok(());
        }

        if !from_node && !self.is_plausible_height(height).await {
            return Ok(());
        }

        let prune_on_fork = from_node || self.bitcoin_rpc.is_none();
        let mut removed = self
            .store
            .record_chain_tip(height, prev_hash, n_bits, prune_on_fork)
            .await?;
        if from_node {
            removed += self.store.truncate_chain_tips_above(height).await?;
        }
        if removed > 0 {
            info!(
                height,
                removed,
                from_node,
                "Chain reorganised below recorded tips — dropped tips above the new tip"
            );
        }

        // Retarget first: a keyset that crosses an epoch boundary must stop
        // accruing before anything else looks at the payout pools.
        if let Some(bits) = n_bits {
            self.detect_and_handle_retarget(height, bits).await?;
        }

        // Check for orphaned blocks
        self.check_for_orphans().await?;

        // Then check for keysets that may need state transitions
        self.check_confirmations(height).await?;

        Ok(())
    }

    /// Guard against a chain tip whose height is implausible given what we know.
    ///
    /// This exists because the mint's expiry clock is the recorded tip height. JDC
    /// once reported a local counter (0, 1, 2, …) rather than the absolute BIP34
    /// height; a mint carrying counter-space tips that suddenly receives a real
    /// mainnet height would see `blocks_elapsed` jump by ~900,000, and every keyset
    /// in Melting would expire on the spot — permanently forfeiting user tokens.
    ///
    /// A forward jump larger than [`MAX_PLAUSIBLE_HEIGHT_JUMP`] is therefore
    /// rejected, and the operator is told to reset `ehash_chain_tips` deliberately
    /// rather than have the mint silently choose which interpretation is right.
    /// A single mint restart against a synced node is unaffected: the stored tip is
    /// already in absolute space.
    async fn is_plausible_height(&self, height: u64) -> bool {
        let Some((last_height, _)) = self.latest_chain_tip().await else {
            // First tip ever — nothing to compare against, so accept it and let
            // it establish the height space.
            return true;
        };

        if height <= last_height {
            // Equal (re-send) or lower (reorg / late message) is unremarkable.
            return true;
        }

        let jump = height - last_height;
        if jump > MAX_PLAUSIBLE_HEIGHT_JUMP {
            error!(
                last_height,
                new_height = height,
                jump,
                "Chain tip height jumped implausibly — refusing to record it. \
                 This usually means recorded tips are in a different height space \
                 (e.g. a legacy relative counter) than the incoming absolute \
                 heights. Accepting it would instantly expire every Melting keyset \
                 and forfeit user tokens. Clear the ehash_chain_tips table to adopt \
                 the new height space."
            );
            return false;
        }

        true
    }

    /// Detect a difficulty retarget and, if one occurred, rotate every active
    /// keyset forward so the epochs stay separated.
    ///
    /// Detection is a change in the tip's nBits against the last persisted epoch.
    /// Three guards keep it from firing spuriously:
    ///
    /// 1. **No stored epoch** → first observation. Record and return; a mint that
    ///    has never seen an epoch has no pre-retarget shares to protect.
    /// 2. **Unchanged nBits** → same epoch, nothing to do.
    /// 3. **Not on an epoch boundary** → ignored when
    ///    `retarget_require_epoch_boundary` is set. Mainnet and signet only change
    ///    difficulty at `height % 2016 == 0`; testnet3's min-difficulty rule flaps
    ///    nBits between ordinary blocks, and honouring that would rotate keysets
    ///    every few minutes.
    ///
    /// The epoch is persisted before rotating, so a crash mid-rotation cannot
    /// re-trigger the same retarget on restart. The cost of that ordering is a
    /// missed rotation if the crash lands in between, which is strictly safer than
    /// rotating twice.
    async fn detect_and_handle_retarget(
        &self,
        height: u64,
        n_bits: u32,
    ) -> Result<(), ManagerError> {
        if !self.config.retarget_detection_enabled {
            return Ok(());
        }

        let stored = self.store.get_chain_epoch().await?;

        let Some((last_n_bits, last_height)) = stored else {
            info!(
                n_bits = format_args!("0x{n_bits:08x}"),
                height, "Recording initial difficulty epoch (no rotation)"
            );
            self.store.set_chain_epoch(n_bits, height).await?;
            return Ok(());
        };

        if n_bits == last_n_bits {
            return Ok(());
        }

        if self.config.retarget_require_epoch_boundary && !height.is_multiple_of(RETARGET_INTERVAL)
        {
            debug!(
                height,
                old_n_bits = format_args!("0x{last_n_bits:08x}"),
                new_n_bits = format_args!("0x{n_bits:08x}"),
                "nBits changed off an epoch boundary — not treating as a retarget"
            );
            return Ok(());
        }

        let new_difficulty = difficulty_from_n_bits(n_bits);

        info!(
            height,
            previous_height = last_height,
            old_n_bits = format_args!("0x{last_n_bits:08x}"),
            new_n_bits = format_args!("0x{n_bits:08x}"),
            new_difficulty,
            "Difficulty retarget detected — rotating keysets for epoch separation"
        );

        // Persist before rotating: better to miss a rotation on a mid-operation
        // crash than to replay one and rotate twice.
        self.store.set_chain_epoch(n_bits, height).await?;

        match self
            .handle_difficulty_retarget(height, new_difficulty)
            .await
        {
            Ok(()) => Ok(()),
            Err(ManagerError::NoActiveKeyset) => {
                // Nothing was accruing, so there is nothing to separate.
                debug!("Retarget with no active keysets — nothing to rotate");
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    /// Run one Bitcoin RPC call off the async runtime.
    ///
    /// `bitcoincore_rpc` is a blocking client with a 15-second default timeout, so
    /// calling it directly from an async task would stall that runtime worker for up
    /// to 15 seconds — long enough to stop serving mint HTTP requests and Sv2
    /// share reports. Every call therefore goes through `spawn_blocking`.
    ///
    /// Returns `None` when no RPC client is configured, so callers can distinguish
    /// "not configured" from "call failed" — a distinction the payout path depends
    /// on, since it must never fall back to a mock coinbase when RPC is present.
    async fn rpc_call<T, F>(&self, f: F) -> Option<Result<T, BitcoinRpcError>>
    where
        F: FnOnce(&dyn BitcoinNode) -> Result<T, BitcoinRpcError> + Send + 'static,
        T: Send + 'static,
    {
        let rpc = self.bitcoin_rpc.clone()?;
        Some(
            match tokio::task::spawn_blocking(move || f(rpc.as_ref())).await {
                Ok(result) => result,
                Err(e) => Err(BitcoinRpcError::Connection(format!(
                    "Bitcoin RPC task failed to complete: {e}"
                ))),
            },
        )
    }

    /// Poll the mint's own Bitcoin node for the chain tip and feed it into the
    /// lifecycle, exactly as an Sv2 `ChainTipUpdate` would.
    ///
    /// This is the backstop that makes epoch separation independent of JDC: a mint
    /// with no miners connected, or one talking to a JDC build that predates nBits
    /// on the wire, still rotates keysets at a retarget. When both sources are live
    /// they agree, and the duplicate tip is absorbed by `record_chain_tip`'s upsert
    /// plus the unchanged-nBits guard in [`Self::detect_and_handle_retarget`].
    ///
    /// A no-op when Bitcoin RPC is not configured.
    pub async fn poll_chain_tip(&self) -> Result<Option<ChainTipInfo>, ManagerError> {
        let Some(result) = self.rpc_call(|rpc| rpc.get_chain_tip_info()).await else {
            return Ok(None);
        };

        let tip = result?;

        self.record_tip(tip.height, tip.block_hash, Some(tip.n_bits), true)
            .await?;

        Ok(Some(tip))
    }

    /// Check if any blocks associated with Calculating keysets have been orphaned.
    ///
    /// For each keyset in Calculating state with a BlockFound trigger, query
    /// Bitcoin RPC to verify the block is still in the canonical chain.
    async fn check_for_orphans(&self) -> Result<(), ManagerError> {
        if self.bitcoin_rpc.is_none() {
            // No RPC client configured, skip orphan detection
            return Ok(());
        }

        let calculating = self.store.get_calculating().await;

        for lifecycle in calculating {
            if let KeysetState::Calculating {
                trigger:
                    PayoutTrigger::BlockFound {
                        block_hash,
                        found_at_height,
                        ..
                    },
                ..
            } = &lifecycle.state
            {
                // Verify the block is still in the canonical chain by its hash,
                // which does not depend on the recorded height being right (it
                // is HEIGHT_UNKNOWN until the node has placed the block).
                let block_hash = *block_hash;
                let Some(status) = self
                    .rpc_call(move |rpc| rpc.is_block_in_chain(&block_hash))
                    .await
                else {
                    return Ok(());
                };

                match status {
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
                        self.mark_orphaned(&lifecycle.keyset_id, block_hash).await?;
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
    ///
    /// Keysets are grouped by the block that triggered them: the N tranche keysets
    /// that rotated on one block found share that block's single coinbase. Each
    /// group is paid out with one [`Self::distribute_payout`] call so the coinbase
    /// is split, not duplicated per keyset.
    ///
    /// With a node configured, maturity is the node's own confirmation count for
    /// the block (`getblockheader`), and `current_height` is not used. A block
    /// the node cannot place on its best chain, or a node that does not answer,
    /// leaves the cohort in Calculating to be retried; orphans are
    /// [`Self::check_for_orphans`]'s job. The node's answer also fills in the
    /// block's real height and parent when the found event recorded them as
    /// unknown.
    ///
    /// Without a node (dev and tests only: block payouts then need
    /// `mock_coinbase_sats`), maturity is `current_height - found_at_height`,
    /// and a block whose height is unknown never matures.
    async fn check_confirmations(&self, current_height: u64) -> Result<(), ManagerError> {
        let calculating = self.store.get_calculating().await;

        // Group by block hash, preserving discovery order:
        // (block hash, recorded height, recorded parent, keyset ids).
        type BlockGroup = ([u8; 32], u64, [u8; 32], Vec<KeysetId>);
        let mut groups: Vec<BlockGroup> = Vec::new();

        for lifecycle in calculating {
            let KeysetState::Calculating {
                trigger:
                    PayoutTrigger::BlockFound {
                        block_hash,
                        prev_hash,
                        found_at_height,
                    },
                ..
            } = &lifecycle.state
            else {
                // LN-triggered keysets melt immediately in `handle_ln_payment`;
                // retarget-triggered ones wait in the bucket for the next payout.
                continue;
            };

            match groups.iter_mut().find(|(hash, ..)| hash == block_hash) {
                Some((.., ids)) => ids.push(lifecycle.keyset_id.clone()),
                None => groups.push((
                    *block_hash,
                    *found_at_height,
                    *prev_hash,
                    vec![lifecycle.keyset_id.clone()],
                )),
            }
        }

        let mut matured: Vec<([u8; 32], Vec<KeysetId>)> = Vec::new();

        for (block_hash, found_at_height, prev_hash, keyset_ids) in groups {
            let blocks_on_top = match self
                .rpc_call(move |node| node.get_block_position(&block_hash))
                .await
            {
                Some(Ok(Some(pos))) if pos.in_best_chain() => {
                    if pos.height != found_at_height
                        || pos.prev_hash.unwrap_or([0u8; 32]) != prev_hash
                    {
                        self.backfill_block_position(
                            &block_hash,
                            &pos,
                            &keyset_ids,
                            found_at_height,
                        )
                        .await?;
                    }
                    pos.blocks_on_top().unwrap_or(0)
                }
                Some(Ok(_)) => {
                    // Not (yet, or no longer) on the node's best chain. A block
                    // the node has not received yet will appear; one that was
                    // reorged out is orphaned by `check_for_orphans`.
                    debug!(
                        block_hash = %hex::encode(block_hash),
                        "Found block is not on the node's best chain — not counting confirmations"
                    );
                    continue;
                }
                Some(Err(e)) => {
                    warn!(
                        block_hash = %hex::encode(block_hash),
                        error = %e,
                        "Could not read the found block's confirmations from the node — will retry"
                    );
                    continue;
                }
                None => {
                    if found_at_height == HEIGHT_UNKNOWN {
                        warn!(
                            block_hash = %hex::encode(block_hash),
                            "Found block height unknown and no Bitcoin node configured — \
                             cannot count confirmations"
                        );
                        continue;
                    }
                    current_height.saturating_sub(found_at_height)
                }
            };

            if blocks_on_top < self.config.coinbase_maturity_blocks {
                continue;
            }

            info!(
                block_hash = %hex::encode(block_hash),
                keysets = keyset_ids.len(),
                confirmations = blocks_on_top,
                "Found block reached maturity, ready for ratio calculation"
            );
            matured.push((block_hash, keyset_ids));
        }

        for (block_hash, keyset_ids) in matured {
            // Query coinbase value based on configuration priority:
            // 1. Bitcoin RPC (if configured): Query actual coinbase value
            //    - On success: use value
            //    - On failure: skip transition, retry on next check (CRITICAL - do not fall back to mock!)
            // 2. Mock value (if RPC not configured): Use mock_coinbase_sats for dev/testing
            // 3. Neither configured: Skip transition, log error
            let rpc_result = self
                .rpc_call(move |rpc| rpc.get_coinbase_value(&block_hash))
                .await;

            let coinbase_sats = if let Some(result) = rpc_result {
                match result {
                    Ok(value) => {
                        info!(
                            block_hash = %hex::encode(block_hash),
                            coinbase_sats = value,
                            keysets = keyset_ids.len(),
                            "Queried coinbase value from Bitcoin RPC"
                        );
                        Some(value)
                    }
                    Err(e) => {
                        // CRITICAL: If RPC is configured but fails, do NOT fall back to mock!
                        // This is a production failure mode - we must retry with real data.
                        error!(
                            block_hash = %hex::encode(block_hash),
                            error = %e,
                            "Failed to query coinbase value from Bitcoin RPC - skipping transition, will retry on next check"
                        );
                        None
                    }
                }
            } else if let Some(mock_coinbase) = self.config.mock_coinbase_sats {
                // Only use mock if RPC is NOT configured (dev/testing only)
                info!(
                    block_hash = %hex::encode(block_hash),
                    mock_coinbase_sats = mock_coinbase,
                    "Using mock coinbase value for ratio calculation (dev/testing mode)"
                );
                Some(mock_coinbase)
            } else {
                error!(
                    block_hash = %hex::encode(block_hash),
                    "No Bitcoin RPC configured and no mock value - cannot calculate ratio"
                );
                None
            };

            if let Some(value) = coinbase_sats {
                if let Err(e) = self.distribute_payout(&keyset_ids, value).await {
                    warn!(
                        block_hash = %hex::encode(block_hash),
                        error = %e,
                        "Failed to distribute coinbase payout to matured keysets"
                    );
                }
            }
        }

        Ok(())
    }

    /// Distribute one payout across every keyset that has a claim on it.
    ///
    /// A payout event (a matured coinbase, or an LN top-up) yields exactly one
    /// sat pool. Every keyset that shares it — the N tranche keysets that rotated
    /// together, plus anything sitting in the orphan/retarget buckets — gets a
    /// **disjoint** slice of that pool, sized by its weighted contribution.
    ///
    /// Disjointness is not cosmetic. `KeysetStore::try_record_redemption` gates a
    /// melt on `(available_sats - paid_out_sats) >= amount` **per row**, so if two
    /// rows both carried the full pool as their `available_sats`, each could pay it
    /// out in full and the mint would owe N× the sats it actually holds. Every row
    /// written here therefore gets its own share, and the shares sum to at most the
    /// post-fee pool.
    ///
    /// Weighting comes from `TrancheConfig::weight` via
    /// [`KeysetLifecycleConfig::calculate_weighted_ratios`]: a keyset's slice is
    /// proportional to `weight[tranche] * issued_ehash`. Higher tranches pay more
    /// per ehash, rewarding the variance miners accept by targeting higher
    /// difficulty. Bucketed keysets are weighted by their own tranche, so an
    /// orphaned high-tranche keyset keeps its premium when it lands in a later
    /// payout round.
    ///
    /// `trigger_keyset_ids` are the keysets this payout is directly for (the
    /// tranche cohort that just matured). Bucket contents are added automatically.
    ///
    /// Ratio precision note: each keyset's `ehash_to_sat_ratio` is computed against
    /// its **own** issuance and slice, not the pool total, so the ratio a miner sees
    /// is the one that actually applies to their tokens.
    pub async fn distribute_payout(
        &self,
        trigger_keyset_ids: &[KeysetId],
        payout_sats: u64,
    ) -> Result<(), ManagerError> {
        // Read before taking the lock: it may be an RPC call.
        let entered_at_height = self.payout_height().await?;
        let _guard = self.rotation_lock.lock().await;
        self.distribute_payout_locked(trigger_keyset_ids, payout_sats, None, entered_at_height)
            .await
    }

    /// [`Self::distribute_payout`] for callers already holding `rotation_lock`.
    ///
    /// Claimants are read under the lock. Each slice is sized by the
    /// keyset's outstanding signed supply `S_k` (see [`SupplySource`]), read
    /// here unless the caller already read it (`supplies`, covering every
    /// claimant) before moving any state. `entered_at_height` starts the melt
    /// window and comes from [`Self::payout_height`], read before the lock.
    async fn distribute_payout_locked(
        &self,
        trigger_keyset_ids: &[KeysetId],
        payout_sats: u64,
        supplies: Option<HashMap<KeysetId, u64>>,
        entered_at_height: u64,
    ) -> Result<(), ManagerError> {
        // A payout is paid once. Callers read the cohort outside the lock (the
        // chain-tip event, the node poll and maintenance all run
        // `check_confirmations`), so a second call for the same coinbase can
        // arrive after the first moved the cohort to Melting. Paying it again
        // would carry the whole pool forward and back it twice.
        //
        // A trigger that is Orphaned lost its block to a reorg between the
        // caller's read and this lock (`check_for_orphans` runs from the tip
        // event and from maintenance). Its coinbase no longer exists, so the
        // payout is refused; the keyset stays in the orphan bucket and the next
        // real payout pays it.
        for id in trigger_keyset_ids {
            if let Some(lc) = self.store.get(id).await {
                if matches!(lc.state, KeysetState::Orphaned { .. }) {
                    warn!(
                        keyset_id = %id,
                        payout_sats,
                        "Payout trigger was orphaned — its coinbase is gone, refusing the payout"
                    );
                    return Ok(());
                }
                if !matches!(lc.state, KeysetState::Calculating { .. }) {
                    warn!(
                        keyset_id = %id,
                        state = %lc.state.name(),
                        payout_sats,
                        "Payout cohort already left Calculating — payout already distributed, ignoring"
                    );
                    return Ok(());
                }
            }
        }

        // Collect claimants: the trigger cohort plus every bucketed keyset.
        // Dedup by id — a keyset must never appear twice or it would be
        // allocated two slices of the same pool.
        let bucketed = self.store.get_orphan_bucket().await;
        let mut claimant_ids: Vec<KeysetId> = Vec::new();
        for id in trigger_keyset_ids.iter().chain(bucketed.iter()) {
            if !claimant_ids.contains(id) {
                claimant_ids.push(id.clone());
            }
        }

        // Load them, dropping any that vanished from the store.
        let mut claimants = Vec::with_capacity(claimant_ids.len());
        for id in &claimant_ids {
            match self.store.get(id).await {
                Some(lc) => claimants.push(lc),
                None => warn!(keyset_id = %id, "Payout claimant not found in store — skipping"),
            }
        }

        // The pool is this payout after fees plus whatever earlier payouts could
        // not allocate (no claimant with issuance, skipped claimants, rounding).
        let carry_in = self.store.get_payout_carryover().await?;
        let pool_sats = self
            .config
            .calculate_available_sats(payout_sats)
            .saturating_add(carry_in);

        if claimants.is_empty() {
            warn!(
                payout_sats,
                pool_sats, "No claimants for payout — carrying the pool to the next payout"
            );
            self.store.set_payout_carryover(pool_sats).await?;
            return Ok(());
        }

        // Weighted split of the single pool, on each claimant's signed supply.
        let supplies = match supplies {
            Some(supplies) => supplies,
            None => {
                let ids: Vec<KeysetId> = claimants.iter().map(|lc| lc.keyset_id.clone()).collect();
                self.read_supplies(&ids).await?
            }
        };
        let supply_of = |lc: &KeysetLifecycle| supplies.get(&lc.keyset_id).copied().unwrap_or(0);
        let issuances: Vec<(usize, u64)> = claimants
            .iter()
            .map(|lc| (lc.tranche_index, supply_of(lc)))
            .collect();
        let weights: Vec<u64> = self.tranches.iter().map(|t| t.weight).collect();
        let allocations =
            KeysetLifecycleConfig::split_weighted_pool(pool_sats, &issuances, &weights);

        // The same clock `check_expiry` counts on anchors the melt window.
        let current_height = entered_at_height;

        let pool_ehash: u64 = issuances.iter().map(|(_, supply)| *supply).sum();
        let allocated_sats: u64 = allocations.iter().map(|(_, sats)| *sats).sum();

        // Disjoint slices must never back more than the pool. Checked before any
        // write so a broken split cannot commit an over-backed payout.
        if allocated_sats > pool_sats {
            error!(
                allocated_sats,
                pool_sats, "Payout slices exceed the pool — refusing to distribute"
            );
            return Err(ManagerError::PayoutExceedsPool {
                allocated_sats,
                pool_sats,
            });
        }

        // Release the carry-over before the slices that consume it are written.
        // A crash part-way then under-pays (the sats stay with the mint) instead
        // of paying the carry-over out a second time on retry.
        if carry_in > 0 {
            self.store.set_payout_carryover(0).await?;
        }
        let mut unallocated_sats = pool_sats - allocated_sats;

        info!(
            payout_sats,
            carry_in,
            pool_sats,
            claimants = claimants.len(),
            pool_ehash,
            allocated_sats,
            entered_at_height = current_height,
            "Distributing payout across keysets"
        );

        // Every claimant is peer to every other, so each records the rest as its
        // bucketed set. This is informational (shown in melt quotes); the sats
        // that back each row are the row's own slice.
        for (mut lifecycle, (ratio, available_sats)) in
            claimants.into_iter().zip(allocations.into_iter())
        {
            let peers: Vec<KeysetId> = claimant_ids
                .iter()
                .filter(|id| **id != lifecycle.keyset_id)
                .cloned()
                .collect();

            // `total_ehash` is this keyset's own supply, matching its own slice —
            // so `available_sats / total_ehash` equals the stored ratio and expiry
            // reports the right unredeemed figures.
            let total_ehash = supply_of(&lifecycle);

            debug!(
                keyset_id = %lifecycle.keyset_id,
                tranche_index = lifecycle.tranche_index,
                credited_ehash = lifecycle.total_issued_ehash,
                outstanding_ehash = total_ehash,
                available_sats,
                ratio,
                "Keyset slice of payout"
            );

            if let Err(e) = lifecycle.transition_to_melting(
                ratio,
                available_sats,
                total_ehash,
                self.config.default_min_melt_sats,
                peers,
                current_height,
            ) {
                // A claimant in an unexpected state must not abort the whole
                // payout — the other claimants still have a valid claim.
                warn!(
                    keyset_id = %lifecycle.keyset_id,
                    state = %lifecycle.state.name(),
                    error = %e,
                    "Skipping claimant that cannot enter Melting"
                );
                unallocated_sats += available_sats;
                continue;
            }
            self.store.update(lifecycle).await?;
        }

        // The bucket has been paid out; clear it so the next round starts fresh.
        self.store.clear_orphan_bucket().await?;

        // Nothing is dropped: sats no claimant took (no issuance anywhere in the
        // pool, a skipped claimant, floor rounding) back the next payout.
        if unallocated_sats > 0 {
            info!(
                unallocated_sats,
                "Carrying unallocated payout sats to the next payout"
            );
            self.store.set_payout_carryover(unallocated_sats).await?;
        }

        Ok(())
    }

    /// Transition a single keyset from Calculating to Melting with the given payout.
    ///
    /// Thin wrapper over [`Self::distribute_payout`] for the single-claimant case.
    /// Prefer `distribute_payout` when several tranche keysets share one payout —
    /// calling this once per keyset with the same `payout_sats` would back each
    /// with the full pool and over-commit the mint N×.
    pub async fn transition_to_melting(
        &self,
        keyset_id: &KeysetId,
        payout_sats: u64,
    ) -> Result<(), ManagerError> {
        if self.store.get(keyset_id).await.is_none() {
            return Err(ManagerError::KeysetNotFound(keyset_id.clone()));
        }
        self.distribute_payout(std::slice::from_ref(keyset_id), payout_sats)
            .await
    }

    /// Mark a keyset as orphaned (its block was orphaned).
    pub async fn mark_orphaned(
        &self,
        keyset_id: &KeysetId,
        block_hash: [u8; 32],
    ) -> Result<(), ManagerError> {
        let _guard = self.rotation_lock.lock().await;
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
    ///
    /// The height is the node's when a node is configured, so a peer-reported
    /// tip cannot run the clock ahead; if the node cannot be reached nothing
    /// expires this round.
    pub async fn check_expiry(&self) -> Result<Vec<KeysetId>, ManagerError> {
        // Read before taking the lock: it may be an RPC call.
        let Some(current_height) = self.chain_height().await else {
            return Ok(Vec::new());
        };
        let _guard = self.rotation_lock.lock().await;

        let melting = self.store.get_melting().await;
        let mut expired = Vec::new();

        for lifecycle in melting {
            if let KeysetState::Melting {
                entered_at_height, ..
            } = &lifecycle.state
            {
                let blocks_elapsed = current_height.saturating_sub(*entered_at_height);

                if blocks_elapsed >= self.config.melting_expiry_blocks {
                    info!(
                        keyset_id = %lifecycle.keyset_id,
                        blocks_elapsed = blocks_elapsed,
                        entered_at_height = entered_at_height,
                        current_height = current_height,
                        "Keyset melting period expired (block-based)"
                    );

                    // A payout in flight still counts against this keyset's
                    // melting row; expire it once every melt has resolved.
                    let lifecycle = match self
                        .store
                        .expire_melting_if_idle(&lifecycle.keyset_id)
                        .await?
                    {
                        ExpireOutcome::Expired(lc) => lc,
                        ExpireOutcome::InFlight(n) => {
                            info!(
                                keyset_id = %lifecycle.keyset_id,
                                in_flight = n,
                                "Deferring expiry until in-flight melts resolve"
                            );
                            continue;
                        }
                        ExpireOutcome::NotMelting => continue,
                    };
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
        let lifecycle = self
            .store
            .get(keyset_id)
            .await
            .ok_or_else(|| ManagerError::KeysetNotFound(keyset_id.clone()))?;

        // Validate against the current row for a descriptive error, then apply
        // with the store's atomic check-and-increment. Writing the lifecycle
        // back would clobber a concurrent `try_record_redemption` and let the
        // keyset pay out more than its slice.
        let mut check = lifecycle;
        check.record_redemption(ehash_amount, sat_amount)?;
        if !self
            .store
            .try_record_redemption(keyset_id, ehash_amount, sat_amount)
            .await?
        {
            return Err(StateTransitionError::InsufficientLiquidity {
                requested: sat_amount,
                available: self
                    .store
                    .get(keyset_id)
                    .await
                    .and_then(|lc| lc.remaining_sats())
                    .unwrap_or(0),
            }
            .into());
        }

        debug!(
            keyset_id = %keyset_id,
            ehash_amount = ehash_amount,
            sat_amount = sat_amount,
            "Recorded redemption"
        );

        Ok(())
    }

    /// Reserve liquidity for melt `quote_id` and record the redemption.
    /// See [`KeysetStore::reserve_melt`].
    pub async fn reserve_melt(
        &self,
        quote_id: &str,
        keyset_id: &KeysetId,
        ehash_amount: u64,
        sat_amount: u64,
        payment_hash: &[u8; 32],
    ) -> Result<MeltReserveOutcome, ManagerError> {
        let outcome = self
            .store
            .reserve_melt(quote_id, keyset_id, ehash_amount, sat_amount, payment_hash)
            .await?;
        debug!(
            quote_id,
            keyset_id = %keyset_id,
            ehash_amount,
            sat_amount,
            outcome = ?outcome,
            "Melt reservation"
        );
        Ok(outcome)
    }

    /// Record a melt refused before any reservation.
    pub async fn reject_melt(
        &self,
        quote_id: &str,
        keyset_id: &KeysetId,
        ehash_amount: u64,
        sat_amount: u64,
        reason: &str,
    ) -> Result<(), ManagerError> {
        Ok(self
            .store
            .reject_melt(quote_id, keyset_id, ehash_amount, sat_amount, reason)
            .await?)
    }

    /// Mark a reserved melt as handed to the LN backend.
    pub async fn mark_melt_dispatching(&self, quote_id: &str) -> Result<bool, ManagerError> {
        Ok(self.store.mark_melt_dispatching(quote_id).await?)
    }

    /// Mark a dispatched melt as in flight.
    pub async fn mark_melt_pending(&self, quote_id: &str) -> Result<bool, ManagerError> {
        Ok(self.store.mark_melt_pending(quote_id).await?)
    }

    /// Mark a melt paid; its reservation becomes the payout.
    pub async fn settle_melt_paid(
        &self,
        quote_id: &str,
        payment_proof: Option<&str>,
    ) -> Result<bool, ManagerError> {
        Ok(self.store.settle_melt_paid(quote_id, payment_proof).await?)
    }

    /// Mark a melt failed and release its reservation (at most once).
    pub async fn fail_melt(&self, quote_id: &str, reason: &str) -> Result<bool, ManagerError> {
        let released = self.store.fail_melt(quote_id, reason).await?;
        if released {
            warn!(quote_id, reason, "Melt failed; released reserved liquidity");
        }
        Ok(released)
    }

    /// Fetch the redemption record for a melt quote.
    pub async fn get_melt_redemption(
        &self,
        quote_id: &str,
    ) -> Result<Option<MeltRedemption>, ManagerError> {
        Ok(self.store.get_melt_redemption(quote_id).await?)
    }

    /// Fetch the redemption record paying `payment_hash`.
    pub async fn get_melt_redemption_by_hash(
        &self,
        payment_hash: &[u8; 32],
    ) -> Result<Option<MeltRedemption>, ManagerError> {
        Ok(self.store.get_melt_redemption_by_hash(payment_hash).await?)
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

    /// Rotate tranche `tranche_index`'s CDK keyset using the injected callback.
    async fn rotate_cdk_keyset(&self, tranche_index: usize) -> Result<KeysetId, ManagerError> {
        let callback = self.rotate_callback.read().await;
        let callback = callback
            .as_ref()
            .ok_or(ManagerError::RotateCallbackNotSet)?;

        callback(tranche_index)
            .await
            .map_err(ManagerError::RotateFailed)
    }

    /// The current cohort: the Active keyset of every tranche unit, in
    /// tranche index order. Legacy-unit rows never rotate (the legacy
    /// migration retires them at startup).
    async fn cohort(&self) -> Vec<KeysetLifecycle> {
        let mut actives: Vec<KeysetLifecycle> = self
            .store
            .get_all_active()
            .await
            .into_iter()
            .filter(|lc| !lc.is_legacy_unit())
            .collect();
        actives.sort_by_key(|lc| lc.tranche_index);
        actives
    }

    /// Outstanding signed supply of `keyset_ids`, the payout basis.
    ///
    /// Without a [`SupplySource`] (tests, or a mint wired without CDK) the
    /// share-time credit stands in for it.
    async fn read_supplies(
        &self,
        keyset_ids: &[KeysetId],
    ) -> Result<HashMap<KeysetId, u64>, ManagerError> {
        let source = self.supply_source.read().await.clone();
        match source {
            Some(source) => source
                .outstanding(keyset_ids)
                .await
                .map_err(ManagerError::SupplyReadFailed),
            None => {
                let mut out = HashMap::with_capacity(keyset_ids.len());
                for id in keyset_ids {
                    let credited = self.store.get(id).await.map(|lc| lc.total_issued_ehash);
                    out.insert(id.clone(), credited.unwrap_or(0));
                }
                Ok(out)
            }
        }
    }

    /// Outstanding signed supply of each keyset, for display. `None` when
    /// no [`SupplySource`] is set or the read failed.
    pub async fn outstanding_supplies(
        &self,
        keyset_ids: &[KeysetId],
    ) -> Option<HashMap<KeysetId, u64>> {
        let source = self.supply_source.read().await.clone()?;
        match source.outstanding(keyset_ids).await {
            Ok(map) => Some(map),
            Err(e) => {
                warn!(error = %e, "Could not read outstanding supply");
                None
            }
        }
    }

    /// Refuse a tranche config that drops a tranche still in use.
    ///
    /// Every non-Expired lifecycle row is weighted by its tranche at payout,
    /// and every tranche unit is registered from the config, so the config
    /// needs at least `1 + max(tranche_index)` tranches. Adding tranches at
    /// the top is fine.
    pub async fn validate_tranche_config(&self) -> Result<(), ManagerError> {
        let needed = self
            .store
            .get_all()
            .await
            .iter()
            .filter(|lc| !lc.state.is_expired())
            .map(|lc| lc.tranche_index + 1)
            .max()
            .unwrap_or(0);
        if self.tranches.len() < needed {
            return Err(ManagerError::TrancheConfigShrunk {
                configured: self.tranches.len(),
                needed,
            });
        }
        Ok(())
    }

    /// One-shot legacy unit migration.
    ///
    /// Every Active row in the legacy `ehash` unit moves to Calculating with a
    /// `UnitMigration` trigger and is bucket-forwarded in its tranche, so the
    /// next payout pays it at its tranche weight. Rows in other states keep
    /// their state and ratio. Keyed on the [`LEGACY_MIGRATION_FLAG`] meta row:
    /// returns `None` if it already ran, else the migrated `(keyset, tranche)`.
    pub async fn migrate_legacy_units(
        &self,
    ) -> Result<Option<Vec<(KeysetId, usize)>>, ManagerError> {
        let _guard = self.rotation_lock.lock().await;
        let migrated = self
            .store
            .migrate_legacy_active(LEGACY_MIGRATION_FLAG)
            .await?;
        if let Some(rows) = &migrated {
            info!(
                count = rows.len(),
                "Migrated legacy ehash keysets to the next payout"
            );
        }
        Ok(migrated)
    }

    /// Startup check that every tranche has exactly one Active lifecycle row,
    /// equal to CDK's active keyset of its unit.
    ///
    /// `cdk_active` maps tranche index to CDK's active keyset of
    /// `ehash-t{index}`. For each tranche:
    /// - row and CDK agree: nothing to do;
    /// - an Active row CDK no longer signs on is retired like a legacy row
    ///   (Calculating with `UnitMigration`, bucket-forwarded in its tranche);
    /// - CDK's keyset has no row yet (a crash between the CDK rotation and
    ///   the lifecycle write): it is adopted;
    /// - CDK's keyset already has a non-Active row (a crash between the
    ///   lifecycle transition and the CDK rotation), or CDK has none: the
    ///   unit is rotated and the new keyset adopted.
    ///
    /// Returns the keysets that became Active.
    pub async fn reconcile_units(
        &self,
        cdk_active: &HashMap<usize, KeysetId>,
    ) -> Result<Vec<KeysetId>, ManagerError> {
        let _guard = self.rotation_lock.lock().await;
        let mut adopted = Vec::new();
        for tranche_idx in 0..self.tranches.len().max(1) {
            let row = self
                .store
                .get_active_for_tranche(tranche_idx)
                .await
                .filter(|lc| !lc.is_legacy_unit());
            let cdk_id = cdk_active.get(&tranche_idx);
            if let (Some(row), Some(cdk_id)) = (&row, cdk_id) {
                if &row.keyset_id == cdk_id {
                    continue;
                }
            }

            if let Some(mut stale) = row {
                let stale_id = stale.keyset_id.clone();
                warn!(
                    keyset_id = %stale_id,
                    tranche_index = tranche_idx,
                    cdk_active = ?cdk_id,
                    "Active lifecycle row is not CDK's active keyset — bucket-forwarding it"
                );
                stale.transition_to_calculating_unit_migration()?;
                self.store.update(stale).await?;
                self.store
                    .add_to_orphan_bucket_for_tranche(stale_id, tranche_idx)
                    .await?;
            }

            let adoptable = match cdk_id {
                Some(id) if self.store.get(id).await.is_none() => Some(id.clone()),
                _ => None,
            };
            let new_id = match adoptable {
                Some(id) => id,
                None => self.rotate_cdk_keyset(tranche_idx).await?,
            };
            self.store
                .upsert(KeysetLifecycle::new_active(new_id.clone(), tranche_idx))
                .await?;
            info!(keyset_id = %new_id, tranche_index = tranche_idx, "Adopted active keyset for tranche unit");
            adopted.push(new_id);
        }
        Ok(adopted)
    }

    /// Returns the most recently recorded chain tip as (height, prev_hash).
    /// Returns None if no chain tip has been recorded yet.
    pub async fn latest_chain_tip(&self) -> Option<(u64, [u8; 32])> {
        self.store.latest_chain_tip().await.ok().flatten()
    }

    /// Height and parent hash of a block just found by a miner.
    ///
    /// With a node configured, both come from the node's `getblockheader` for
    /// the block. The found-block report often arrives before the node has the
    /// block; then, as when the node cannot be reached or places the block off
    /// its best chain, the height is [`HEIGHT_UNKNOWN`] and the parent all
    /// zeroes. No confirmations are counted for an unknown height:
    /// [`Self::check_confirmations`] asks the node again and fills them in.
    /// Recorded tips are never used for the height when a node is available,
    /// since they can lag the chain (JDC down, mint restarted) or be stale
    /// after a reorg.
    ///
    /// Without a node (dev and tests only), the block is placed relative to
    /// the latest recorded tip, `(tip height, tip block hash)`: one above it
    /// with that tip as parent, or at the tip's height if the tip already names
    /// the block. With no recorded tip the height is unknown.
    pub async fn found_block_position(&self, block_hash: &[u8; 32]) -> (u64, [u8; 32]) {
        const UNKNOWN: (u64, [u8; 32]) = (HEIGHT_UNKNOWN, [0u8; 32]);

        let hash = *block_hash;
        if let Some(result) = self
            .rpc_call(move |node| node.get_block_position(&hash))
            .await
        {
            match result {
                Ok(Some(pos)) if pos.in_best_chain() => {
                    return (pos.height, pos.prev_hash.unwrap_or([0u8; 32]));
                }
                Ok(Some(_)) => warn!(
                    block_hash = %hex::encode(block_hash),
                    "Found block is not on the node's best chain — height left unknown"
                ),
                Ok(None) => info!(
                    block_hash = %hex::encode(block_hash),
                    "Node does not have the found block yet — height resolved on a later check"
                ),
                Err(e) => warn!(
                    block_hash = %hex::encode(block_hash),
                    error = %e,
                    "Could not ask the node for the found block — height resolved on a later check"
                ),
            }
            return UNKNOWN;
        }

        let Some((tip_height, tip_hash)) = self.latest_chain_tip().await else {
            return UNKNOWN;
        };
        if &tip_hash == block_hash {
            let parent = match tip_height.checked_sub(1) {
                Some(h) => self.store.get_chain_tip(h).await.unwrap_or([0u8; 32]),
                None => [0u8; 32],
            };
            (tip_height, parent)
        } else {
            (tip_height + 1, tip_hash)
        }
    }

    /// Store the node's height and parent for a cohort's found block.
    async fn backfill_block_position(
        &self,
        block_hash: &[u8; 32],
        pos: &BlockPosition,
        keyset_ids: &[KeysetId],
        recorded_height: u64,
    ) -> Result<(), ManagerError> {
        let prev_hash = pos.prev_hash.unwrap_or([0u8; 32]);
        for id in keyset_ids {
            self.store
                .set_block_found_position(id, block_hash, pos.height, &prev_hash)
                .await?;
        }
        info!(
            block_hash = %hex::encode(block_hash),
            recorded_height,
            node_height = pos.height,
            prev_hash = %hex::encode(prev_hash),
            keysets = keyset_ids.len(),
            "Recorded the found block's position from the node"
        );
        Ok(())
    }

    /// Current chain height for the expiry clock and maintenance.
    ///
    /// The node's block count when a node is configured (`None` if it cannot
    /// be reached, so nothing height-driven runs on a guess); otherwise the
    /// latest recorded tip.
    async fn chain_height(&self) -> Option<u64> {
        match self.rpc_call(|node| node.get_block_count()).await {
            Some(Ok(height)) => Some(height),
            Some(Err(e)) => {
                warn!(error = %e, "Could not read the block count from the node — skipping");
                None
            }
            None => self.latest_chain_tip().await.map(|(h, _)| h),
        }
    }

    /// Height a payout's melt window starts at: the same clock
    /// [`Self::check_expiry`] counts on, so the window is always
    /// `melting_expiry_blocks` long.
    ///
    /// The node's block count when a node is configured. Recorded tips are
    /// not used then: they lag the node, and a height behind the node's
    /// would shorten the window, or expire the payout at the next
    /// maintenance. A node that cannot be reached is an error, so the payout
    /// is retried (block payouts stay in Calculating) instead of being
    /// anchored on a guess. Without a node, the latest recorded tip (0 if
    /// none).
    async fn payout_height(&self) -> Result<u64, ManagerError> {
        match self.rpc_call(|node| node.get_block_count()).await {
            Some(result) => Ok(result?),
            None => Ok(self.latest_chain_tip().await.map(|(h, _)| h).unwrap_or(0)),
        }
    }

    /// Run periodic maintenance tasks.
    /// Should be called from a background task.
    pub async fn run_maintenance(&self) -> Result<MaintenanceReport, ManagerError> {
        let mut report = MaintenanceReport::default();

        // Check for expired keysets
        let expired = self.check_expiry().await?;
        report.expired_keysets = expired.len();

        // Re-check confirmations and orphan status against the node (or, without
        // one, the latest stored chain tip). This ensures lifecycle transitions
        // advance even when no new ChainTipUpdate has arrived (e.g.,
        // JDC-to-bitcoind IPC connection temporarily broken), and resolves the
        // height of a found block the node did not have when it was reported.
        if let Some(height) = self.chain_height().await {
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

    #[error("Payout slices ({allocated_sats} sats) exceed the pool ({pool_sats} sats)")]
    PayoutExceedsPool { allocated_sats: u64, pool_sats: u64 },

    #[error("Could not read outstanding supply: {0}")]
    SupplyReadFailed(String),

    #[error(
        "Tranche config has {configured} tranches but live keysets need at least {needed}; \
         tranches can be added at the top but not removed"
    )]
    TrancheConfigShrunk { configured: usize, needed: usize },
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
            retarget_detection_enabled: true,
            retarget_require_epoch_boundary: false,
            retarget_poll_interval_secs: 600,
        }
    }

    fn single_tranche() -> Vec<TrancheConfig> {
        vec![TrancheConfig {
            floor: 0.0,
            ceiling: 10.0,
            base_reward: 100,
            weight: 1,
        }]
    }

    async fn test_manager() -> KeysetLifecycleManager {
        let store = Arc::new(KeysetStore::new_in_memory());
        KeysetLifecycleManager::new(test_config(), store, single_tranche())
    }

    async fn test_manager_multi_tranche() -> KeysetLifecycleManager {
        use std::sync::atomic::{AtomicU64, Ordering};
        let store = Arc::new(KeysetStore::new_in_memory());
        let manager =
            KeysetLifecycleManager::new(test_config(), store, crate::config::default_tranches());
        let counter = Arc::new(AtomicU64::new(100));
        let rotate_cb: RotateCallback = Box::new(move |_tranche| {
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
        assert_eq!(
            all_active.len(),
            5,
            "Should have one active keyset per tranche"
        );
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
    async fn test_record_issued_batch_for_tranches_aggregates() {
        let manager = test_manager_multi_tranche().await;
        manager
            .initialize_active_keysets("keyset0".to_string())
            .await
            .unwrap();

        let totals = manager
            .record_issued_batch_for_tranches(&[(0, 100), (1, 200), (0, 50)])
            .await
            .unwrap();

        let ks0 = manager.store.get_active_for_tranche(0).await.unwrap();
        let ks1 = manager.store.get_active_for_tranche(1).await.unwrap();
        assert_eq!(totals.get(&ks0.keyset_id), Some(&150));
        assert_eq!(totals.get(&ks1.keyset_id), Some(&200));
        assert_eq!(
            manager
                .store
                .get(&ks0.keyset_id)
                .await
                .unwrap()
                .total_issued_ehash,
            150
        );
        assert_eq!(
            manager
                .store
                .get(&ks1.keyset_id)
                .await
                .unwrap()
                .total_issued_ehash,
            200
        );
    }

    #[tokio::test]
    async fn test_record_issued_batch_respects_rotation_boundary() {
        let manager = test_manager_multi_tranche().await;
        manager
            .initialize_active_keysets("keyset0".to_string())
            .await
            .unwrap();

        let old_id = manager
            .store
            .get_active_for_tranche(0)
            .await
            .unwrap()
            .keyset_id;
        manager
            .record_issued_batch_for_tranches(&[(0, 100), (0, 50)])
            .await
            .unwrap();

        manager
            .handle_block_found([0x11; 32], [0; 32], 10)
            .await
            .unwrap();

        let new_id = manager
            .store
            .get_active_for_tranche(0)
            .await
            .unwrap()
            .keyset_id;
        assert_ne!(old_id, new_id);

        manager
            .record_issued_batch_for_tranches(&[(0, 25)])
            .await
            .unwrap();

        assert_eq!(
            manager.store.get(&old_id).await.unwrap().total_issued_ehash,
            150,
            "pre-rotation credits stay on the old cohort"
        );
        assert_eq!(
            manager.store.get(&new_id).await.unwrap().total_issued_ehash,
            25,
            "post-rotation credits land on the new cohort"
        );
    }

    #[tokio::test]
    async fn test_record_issued_batch_no_active() {
        let manager = test_manager().await;
        let result = manager.record_issued_batch_for_tranches(&[(0, 100)]).await;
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

        let info = manager.get_melt_info(&"keyset1".to_string()).await.unwrap();
        assert!(info.is_none());
    }

    #[tokio::test]
    async fn test_check_expiry_waits_for_in_flight_melts() {
        let store = Arc::new(KeysetStore::new_in_memory());
        let mut lc = KeysetLifecycle::new_active("ks_busy".to_string(), 0);
        lc.transition_to_calculating_ln([1u8; 32], 100_000).unwrap();
        lc.transition_to_melting(0.001, 100_000, 100_000_000, 1000, vec![], 100)
            .unwrap();
        store.upsert(lc).await.unwrap();
        let manager = KeysetLifecycleManager::new(test_config(), store.clone(), single_tranche());

        let ks = "ks_busy".to_string();
        manager
            .reserve_melt("q1", &ks, 2_000_000, 2_000, &[7u8; 32])
            .await
            .unwrap();
        manager.mark_melt_dispatching("q1").await.unwrap();
        // entered at 100 with a 10-block window: 200 is well past expiry.
        store
            .record_chain_tip(200, [9u8; 32], None, true)
            .await
            .unwrap();

        assert!(manager.check_expiry().await.unwrap().is_empty());
        assert!(store.get(&ks).await.unwrap().state.is_melting());

        manager.mark_melt_pending("q1").await.unwrap();
        assert!(manager.check_expiry().await.unwrap().is_empty());

        manager.fail_melt("q1", "ln failed").await.unwrap();
        assert_eq!(manager.check_expiry().await.unwrap(), vec![ks.clone()]);
        assert!(matches!(
            store.get(&ks).await.unwrap().state,
            KeysetState::Expired {
                unredeemed_sats: 100_000,
                ..
            }
        ));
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

        // The 1M sat pool is split, not duplicated: 2% fee leaves 980k available,
        // and equal issuance in the same tranche means 490k each. Each row carries
        // its OWN issuance as total_ehash so ratio == available/total_ehash.
        for lc in [&lifecycle1, &lifecycle2] {
            let KeysetState::Melting {
                total_ehash,
                available_sats,
                ehash_to_sat_ratio,
                ..
            } = &lc.state
            else {
                panic!("{} should be Melting", lc.keyset_id);
            };
            assert_eq!(*total_ehash, 500_000, "{} owns its issuance", lc.keyset_id);
            assert_eq!(
                *available_sats, 490_000,
                "{} gets half the pool",
                lc.keyset_id
            );
            assert!((ehash_to_sat_ratio - 0.98).abs() < 1e-9);
        }

        // C2 invariant: the mint must never back more sats than it holds.
        let backed: u64 = [&lifecycle1, &lifecycle2]
            .iter()
            .map(|lc| match &lc.state {
                KeysetState::Melting { available_sats, .. } => *available_sats,
                _ => 0,
            })
            .sum();
        assert!(
            backed <= 980_000,
            "backed {backed} exceeds the post-fee pool"
        );
    }

    // Helper: put a keyset into Calculating state with a BlockFound trigger
    async fn setup_calculating(
        manager: &KeysetLifecycleManager,
        id: &str,
        block_hash: [u8; 32],
        height: u64,
        ehash: u64,
    ) {
        manager
            .initialize_active_keysets(id.to_string())
            .await
            .unwrap();
        manager.record_issued(ehash).await.unwrap();
        let mut lc = manager.store.get(&id.to_string()).await.unwrap();
        lc.transition_to_calculating_block(block_hash, [0x00; 32], height)
            .unwrap();
        manager.store.update(lc).await.unwrap();
    }

    #[tokio::test]
    async fn test_chained_orphans_combined_in_melt() {
        // Two orphaned keysets + one normal calculating keyset all melt together
        let manager = test_manager().await;

        setup_calculating(&manager, "keyset1", [0x11; 32], 100, 300_000).await;
        manager
            .mark_orphaned(&"keyset1".to_string(), [0x11; 32])
            .await
            .unwrap();

        // keyset2 must be manually upserted since rotation isn't called
        let lc2 = KeysetLifecycle::new_active("keyset2".to_string(), 0);
        manager.store.upsert(lc2).await.unwrap();
        manager.record_issued(400_000).await.unwrap();
        let mut lc2 = manager.store.get(&"keyset2".to_string()).await.unwrap();
        lc2.transition_to_calculating_block([0x22; 32], [0x00; 32], 101)
            .unwrap();
        manager.store.update(lc2).await.unwrap();
        manager
            .mark_orphaned(&"keyset2".to_string(), [0x22; 32])
            .await
            .unwrap();

        // keyset3 is the one that reaches maturity and triggers the melt
        let lc3 = KeysetLifecycle::new_active("keyset3".to_string(), 0);
        manager.store.upsert(lc3).await.unwrap();
        manager.record_issued(300_000).await.unwrap();
        let mut lc3 = manager.store.get(&"keyset3".to_string()).await.unwrap();
        lc3.transition_to_calculating_block([0x33; 32], [0x00; 32], 102)
            .unwrap();
        manager.store.update(lc3).await.unwrap();

        manager
            .transition_to_melting(&"keyset3".to_string(), 1_000_000)
            .await
            .unwrap();

        // All three melt together, each backed by a disjoint slice of the single
        // 1M sat pool (980k after the 2% fee), proportional to its own issuance:
        // 300k/1M → 294k, 400k/1M → 392k, 300k/1M → 294k.
        let expected: [(&str, u64, u64); 3] = [
            ("keyset1", 300_000, 294_000),
            ("keyset2", 400_000, 392_000),
            ("keyset3", 300_000, 294_000),
        ];

        let mut backed = 0u64;
        for (id, issued, slice) in expected {
            let lc = manager.store.get(&id.to_string()).await.unwrap();
            let KeysetState::Melting {
                total_ehash,
                available_sats,
                ..
            } = &lc.state
            else {
                panic!("{id} should be Melting");
            };
            assert_eq!(*total_ehash, issued, "{id} total_ehash is its own issuance");
            assert_eq!(*available_sats, slice, "{id} slice of the pool");
            backed += *available_sats;
        }

        // C2 invariant: slices are disjoint and sum to at most the post-fee pool.
        assert!(
            backed <= 980_000,
            "backed {backed} exceeds the post-fee pool"
        );

        // Orphan bucket should be cleared
        assert!(manager.store.get_orphan_bucket().await.is_empty());
    }

    #[tokio::test]
    async fn test_payout_for_orphaned_trigger_is_refused() {
        // A matured block is orphaned between check_confirmations reading it and
        // distribute_payout taking the lock. Its coinbase is gone: the payout must
        // not pay anyone or move the carry-over, and the orphan stays bucketed.
        let manager = test_manager().await;

        setup_calculating(&manager, "keyset1", [0x11; 32], 100, 300_000).await;
        manager
            .mark_orphaned(&"keyset1".to_string(), [0x11; 32])
            .await
            .unwrap();

        let lc2 = KeysetLifecycle::new_active("keyset2".to_string(), 0);
        manager.store.upsert(lc2).await.unwrap();
        manager.record_issued(400_000).await.unwrap();
        let mut lc2 = manager.store.get(&"keyset2".to_string()).await.unwrap();
        lc2.transition_to_calculating_block([0x22; 32], [0x00; 32], 101)
            .unwrap();
        manager.store.update(lc2).await.unwrap();
        manager
            .mark_orphaned(&"keyset2".to_string(), [0x22; 32])
            .await
            .unwrap();

        manager
            .distribute_payout(&["keyset2".to_string()], 1_000_000)
            .await
            .unwrap();

        for id in ["keyset1", "keyset2"] {
            let lc = manager.store.get(&id.to_string()).await.unwrap();
            assert!(
                matches!(lc.state, KeysetState::Orphaned { .. }),
                "{id} must stay Orphaned, got {}",
                lc.state.name()
            );
        }
        let mut bucket = manager.store.get_orphan_bucket().await;
        bucket.sort();
        assert_eq!(bucket, vec!["keyset1".to_string(), "keyset2".to_string()]);
        assert_eq!(manager.store.get_payout_carryover().await.unwrap(), 0);

        // The next real payout pays both orphans, once.
        let lc3 = KeysetLifecycle::new_active("keyset3".to_string(), 0);
        manager.store.upsert(lc3).await.unwrap();
        manager.record_issued(300_000).await.unwrap();
        let mut lc3 = manager.store.get(&"keyset3".to_string()).await.unwrap();
        lc3.transition_to_calculating_block([0x33; 32], [0x00; 32], 102)
            .unwrap();
        manager.store.update(lc3).await.unwrap();
        manager
            .distribute_payout(&["keyset3".to_string()], 1_000_000)
            .await
            .unwrap();

        // 980k after the 2% fee, split 300k/400k/300k.
        for (id, slice) in [
            ("keyset1", 294_000),
            ("keyset2", 392_000),
            ("keyset3", 294_000),
        ] {
            let lc = manager.store.get(&id.to_string()).await.unwrap();
            let KeysetState::Melting { available_sats, .. } = &lc.state else {
                panic!("{id} should be Melting, got {}", lc.state.name());
            };
            assert_eq!(*available_sats, slice, "{id} slice of the pool");
        }
        assert!(manager.store.get_orphan_bucket().await.is_empty());
    }

    #[tokio::test]
    async fn test_orphan_bucket_cleared_after_melt() {
        let manager = test_manager().await;

        setup_calculating(&manager, "keyset1", [0x42; 32], 100, 500_000).await;
        manager
            .mark_orphaned(&"keyset1".to_string(), [0x42; 32])
            .await
            .unwrap();

        assert_eq!(manager.store.get_orphan_bucket().await.len(), 1);

        let lc2 = KeysetLifecycle::new_active("keyset2".to_string(), 0);
        manager.store.upsert(lc2).await.unwrap();
        manager.record_issued(500_000).await.unwrap();
        let mut lc2 = manager.store.get(&"keyset2".to_string()).await.unwrap();
        lc2.transition_to_calculating_block([0x43; 32], [0x00; 32], 101)
            .unwrap();
        manager.store.update(lc2).await.unwrap();

        manager
            .transition_to_melting(&"keyset2".to_string(), 1_000_000)
            .await
            .unwrap();

        assert!(
            manager.store.get_orphan_bucket().await.is_empty(),
            "Bucket must be empty after melt"
        );
    }

    #[tokio::test]
    async fn test_mark_orphaned_wrong_state_fails() {
        let manager = test_manager().await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();

        // Active keyset (not Calculating) cannot be orphaned
        let result = manager
            .mark_orphaned(&"keyset1".to_string(), [0x42; 32])
            .await;
        assert!(
            result.is_err(),
            "Should fail to orphan a non-Calculating keyset"
        );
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
            retarget_detection_enabled: true,
            retarget_require_epoch_boundary: false,
            retarget_poll_interval_secs: 600,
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
        manager
            .record_chain_tip(105, [0x50; 32], None)
            .await
            .unwrap();

        // Keyset should have auto-transitioned to melting
        let lifecycle = manager.store.get(&"keyset1".to_string()).await.unwrap();
        assert!(
            lifecycle.state.is_melting(),
            "Expected keyset to be in Melting state"
        );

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

    // ---- Difficulty-epoch separation ----

    /// Mainnet nBits values either side of a real retarget, for readability.
    const N_BITS_EPOCH_A: u32 = 0x1703_1abc;
    const N_BITS_EPOCH_B: u32 = 0x1702_f0d1;

    fn boundary_config() -> KeysetLifecycleConfig {
        KeysetLifecycleConfig {
            retarget_require_epoch_boundary: true,
            ..test_config()
        }
    }

    async fn retarget_manager(config: KeysetLifecycleConfig) -> KeysetLifecycleManager {
        use std::sync::atomic::{AtomicU64, Ordering};
        let store = Arc::new(KeysetStore::new_in_memory());
        let manager = KeysetLifecycleManager::new(config, store, single_tranche());
        let counter = Arc::new(AtomicU64::new(2));
        let rotate_cb: RotateCallback = Box::new(move |_tranche| {
            let counter = Arc::clone(&counter);
            Box::pin(async move {
                let n = counter.fetch_add(1, Ordering::SeqCst);
                Ok(format!("keyset{n}"))
            })
        });
        manager.set_rotate_callback(rotate_cb).await;
        manager
    }

    #[tokio::test]
    async fn test_first_nbits_observation_does_not_rotate() {
        let manager = retarget_manager(test_config()).await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();
        manager.record_issued(100_000).await.unwrap();

        manager
            .record_chain_tip(800_000, [0x01; 32], Some(N_BITS_EPOCH_A))
            .await
            .unwrap();

        // Epoch recorded, but nothing rotated — there is no earlier epoch to separate.
        assert_eq!(
            manager.store.get_chain_epoch().await.unwrap(),
            Some((N_BITS_EPOCH_A, 800_000))
        );
        let active = manager.store.get_active().await.unwrap();
        assert_eq!(active.keyset_id, "keyset1");
        assert!(manager.store.get_orphan_bucket().await.is_empty());
    }

    /// A retarget observed with no Active keyset at all must be absorbed, not
    /// surfaced as an error. `handle_difficulty_retarget` returns
    /// `NoActiveKeyset` in that case, and `detect_and_handle_retarget`
    /// deliberately swallows it: nothing was accruing, so there is nothing to
    /// separate. Bubbling it up would make the Sv2 chain-tip handler and the RPC
    /// poller log spurious errors on every tip before the first keyset exists.
    #[tokio::test]
    async fn test_retarget_with_no_active_keyset_is_not_an_error() {
        let manager = retarget_manager(boundary_config()).await;
        // Deliberately no initialize_active_keysets().

        manager
            .record_chain_tip(800_352, [0x01; 32], Some(N_BITS_EPOCH_A))
            .await
            .expect("first observation must succeed with no keysets");
        manager
            .record_chain_tip(802_368, [0x02; 32], Some(N_BITS_EPOCH_B))
            .await
            .expect("retarget with no active keyset must be absorbed, not an error");

        // The epoch still advances, so the next retarget is measured from here.
        assert_eq!(
            manager.store.get_chain_epoch().await.unwrap(),
            Some((N_BITS_EPOCH_B, 802_368))
        );
        assert!(manager.store.get_orphan_bucket().await.is_empty());
    }

    /// The new epoch must be persisted even when rotation finds nothing to do.
    ///
    /// Ordering is deliberate: `set_chain_epoch` happens *before*
    /// `handle_difficulty_retarget`, so a crash mid-rotation loses a rotation
    /// rather than replaying one. Replaying would rotate twice and split one
    /// epoch's shares across two payout pools.
    #[tokio::test]
    async fn test_retarget_persists_epoch_before_rotating() {
        let manager = retarget_manager(boundary_config()).await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();
        // Zero issuance: rotation short-circuits, but the epoch must still advance.
        manager
            .record_chain_tip(800_352, [0x01; 32], Some(N_BITS_EPOCH_A))
            .await
            .unwrap();
        manager
            .record_chain_tip(802_368, [0x02; 32], Some(N_BITS_EPOCH_B))
            .await
            .unwrap();

        assert_eq!(
            manager.store.get_chain_epoch().await.unwrap(),
            Some((N_BITS_EPOCH_B, 802_368)),
            "epoch must advance even when no keyset needed rotating"
        );
        // Nothing issued, so keyset1 stays Active rather than stranding an empty
        // keyset in the bucket.
        assert_eq!(
            manager.store.get_active().await.unwrap().keyset_id,
            "keyset1"
        );
        assert!(manager.store.get_orphan_bucket().await.is_empty());

        // And because the epoch advanced, re-reporting the same nBits is a no-op
        // rather than a second rotation.
        manager
            .record_chain_tip(804_384, [0x03; 32], Some(N_BITS_EPOCH_B))
            .await
            .unwrap();
        assert!(manager.store.get_orphan_bucket().await.is_empty());
    }

    #[tokio::test]
    async fn test_unchanged_nbits_does_not_rotate() {
        let manager = retarget_manager(test_config()).await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();
        manager.record_issued(100_000).await.unwrap();

        manager
            .record_chain_tip(800_000, [0x01; 32], Some(N_BITS_EPOCH_A))
            .await
            .unwrap();
        manager
            .record_chain_tip(800_001, [0x02; 32], Some(N_BITS_EPOCH_A))
            .await
            .unwrap();
        manager
            .record_chain_tip(800_002, [0x03; 32], Some(N_BITS_EPOCH_A))
            .await
            .unwrap();

        assert_eq!(
            manager.store.get_active().await.unwrap().keyset_id,
            "keyset1"
        );
        assert!(manager.store.get_orphan_bucket().await.is_empty());
    }

    #[tokio::test]
    async fn test_retarget_rotates_active_keyset_forward() {
        let manager = retarget_manager(test_config()).await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();
        manager.record_issued(100_000).await.unwrap();

        // Establish the epoch, then cross into a new one.
        manager
            .record_chain_tip(801_360, [0x01; 32], Some(N_BITS_EPOCH_A))
            .await
            .unwrap();
        manager
            .record_chain_tip(801_361, [0x02; 32], Some(N_BITS_EPOCH_B))
            .await
            .unwrap();

        // The old keyset stopped accruing and is waiting in the bucket...
        let old = manager.store.get(&"keyset1".to_string()).await.unwrap();
        assert!(
            matches!(
                &old.state,
                KeysetState::Calculating {
                    trigger: PayoutTrigger::DifficultyRetarget { .. },
                    ..
                }
            ),
            "expected DifficultyRetarget trigger, got {}",
            old.state.name()
        );
        assert!(manager
            .store
            .get_orphan_bucket()
            .await
            .contains(&"keyset1".to_string()));

        // ...and a fresh keyset accrues the new epoch's shares.
        let active = manager.store.get_active().await.unwrap();
        assert_ne!(
            active.keyset_id, "keyset1",
            "a new keyset must accrue post-retarget shares"
        );
        assert_eq!(active.total_issued_ehash, 0);

        // The new epoch is persisted, so a restart will not re-detect this retarget.
        assert_eq!(
            manager.store.get_chain_epoch().await.unwrap(),
            Some((N_BITS_EPOCH_B, 801_361))
        );
    }

    #[tokio::test]
    async fn test_retarget_off_boundary_ignored_when_required() {
        let manager = retarget_manager(boundary_config()).await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();
        manager.record_issued(100_000).await.unwrap();

        manager
            .record_chain_tip(800_000, [0x01; 32], Some(N_BITS_EPOCH_A))
            .await
            .unwrap();
        // 800_001 % 2016 != 0 — testnet3's min-difficulty rule flaps nBits like this.
        manager
            .record_chain_tip(800_001, [0x02; 32], Some(N_BITS_EPOCH_B))
            .await
            .unwrap();

        assert_eq!(
            manager.store.get_active().await.unwrap().keyset_id,
            "keyset1"
        );
        assert!(manager.store.get_orphan_bucket().await.is_empty());

        // A change on a real boundary (2016 * 397 = 800_352) does rotate.
        manager
            .record_chain_tip(800_352, [0x03; 32], Some(N_BITS_EPOCH_B))
            .await
            .unwrap();
        assert_ne!(
            manager.store.get_active().await.unwrap().keyset_id,
            "keyset1"
        );
    }

    #[tokio::test]
    async fn test_retarget_detection_can_be_disabled() {
        let config = KeysetLifecycleConfig {
            retarget_detection_enabled: false,
            ..test_config()
        };
        let manager = retarget_manager(config).await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();
        manager.record_issued(100_000).await.unwrap();

        manager
            .record_chain_tip(800_000, [0x01; 32], Some(N_BITS_EPOCH_A))
            .await
            .unwrap();
        manager
            .record_chain_tip(800_001, [0x02; 32], Some(N_BITS_EPOCH_B))
            .await
            .unwrap();

        assert_eq!(
            manager.store.get_active().await.unwrap().keyset_id,
            "keyset1"
        );
        assert!(manager.store.get_chain_epoch().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn test_retarget_skips_keyset_that_issued_nothing() {
        let manager = retarget_manager(test_config()).await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();
        // No record_issued — nothing to protect from commingling.

        manager
            .record_chain_tip(800_000, [0x01; 32], Some(N_BITS_EPOCH_A))
            .await
            .unwrap();
        manager
            .record_chain_tip(800_001, [0x02; 32], Some(N_BITS_EPOCH_B))
            .await
            .unwrap();

        // Left Active across the boundary rather than stranding an empty keyset.
        assert_eq!(
            manager.store.get_active().await.unwrap().keyset_id,
            "keyset1"
        );
        assert!(manager.store.get_orphan_bucket().await.is_empty());
    }

    #[tokio::test]
    async fn test_retarget_keyset_gets_exactly_one_slice() {
        // A retarget keyset is both Calculating and bucketed. It must be paid once:
        // `check_confirmations` only matures BlockFound triggers, and
        // `distribute_payout` dedups claimants.
        let manager = retarget_manager(test_config()).await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();
        manager.record_issued(400_000).await.unwrap();

        manager
            .record_chain_tip(800_000, [0x01; 32], Some(N_BITS_EPOCH_A))
            .await
            .unwrap();
        manager
            .record_chain_tip(800_001, [0x02; 32], Some(N_BITS_EPOCH_B))
            .await
            .unwrap();

        let new_id = manager.store.get_active().await.unwrap().keyset_id;
        manager.record_issued(600_000).await.unwrap();

        // The new keyset finds a block; the bucketed retarget keyset joins the payout.
        let mut new_lc = manager.store.get(&new_id).await.unwrap();
        new_lc
            .transition_to_calculating_block([0x99; 32], [0x02; 32], 800_002)
            .unwrap();
        manager.store.update(new_lc).await.unwrap();

        manager
            .distribute_payout(std::slice::from_ref(&new_id), 1_000_000)
            .await
            .unwrap();

        // 980k post-fee split 400k:600k → 392k and 588k. Exactly one slice each.
        let old = manager.store.get(&"keyset1".to_string()).await.unwrap();
        let new = manager.store.get(&new_id).await.unwrap();
        let slice = |lc: &KeysetLifecycle| match &lc.state {
            KeysetState::Melting { available_sats, .. } => *available_sats,
            other => panic!("expected Melting, got {}", other.name()),
        };
        assert_eq!(slice(&old), 392_000);
        assert_eq!(slice(&new), 588_000);
        assert_eq!(slice(&old) + slice(&new), 980_000);
    }

    #[tokio::test]
    async fn test_distribute_payout_dedups_claimants() {
        // Passing the same keyset twice (trigger cohort overlapping the bucket)
        // must not earn it two slices of the pool.
        let manager = test_manager().await;
        setup_calculating(&manager, "keyset1", [0x11; 32], 100, 500_000).await;

        let id = "keyset1".to_string();
        manager
            .distribute_payout(&[id.clone(), id.clone()], 1_000_000)
            .await
            .unwrap();

        let lc = manager.store.get(&id).await.unwrap();
        let KeysetState::Melting { available_sats, .. } = &lc.state else {
            panic!("expected Melting");
        };
        assert_eq!(*available_sats, 980_000, "the whole pool, once — not twice");
    }

    // ---- Payout pool accounting ----

    #[tokio::test]
    async fn test_repeated_payout_for_same_cohort_is_ignored() {
        // Concurrent check_confirmations calls read the same Calculating cohort
        // outside the lock; the second payout must not back the coinbase again.
        let manager = test_manager_multi_tranche().await;
        manager
            .initialize_active_keysets("keyset0".to_string())
            .await
            .unwrap();
        manager.record_issued_for_tranche(1, 100).await.unwrap();
        manager
            .handle_block_found([0x44; 32], [0; 32], 10)
            .await
            .unwrap();
        let cohort = calculating_ids(&manager.store.get_all().await);
        let pool = manager.config.calculate_available_sats(1_000_000);

        let (a, b) = tokio::join!(
            manager.distribute_payout(&cohort, 1_000_000),
            manager.distribute_payout(&cohort, 1_000_000)
        );
        a.unwrap();
        b.unwrap();

        let backed: u64 = manager
            .store
            .get_melting()
            .await
            .iter()
            .map(melting_sats)
            .sum();
        let carry = manager.store.get_payout_carryover().await.unwrap();
        assert_eq!(backed, pool, "the coinbase backs the cohort once");
        assert_eq!(
            carry, 0,
            "a repeated payout must not carry the pool forward"
        );
    }

    fn calculating_ids(all: &[KeysetLifecycle]) -> Vec<KeysetId> {
        all.iter()
            .filter(|lc| matches!(lc.state, KeysetState::Calculating { .. }))
            .map(|lc| lc.keyset_id.clone())
            .collect()
    }

    fn melting_sats(lc: &KeysetLifecycle) -> u64 {
        match &lc.state {
            KeysetState::Melting { available_sats, .. } => *available_sats,
            other => panic!("expected Melting, got {}", other.name()),
        }
    }

    /// Regression for payout-zero: the keyset credited with the cohort's
    /// issuance must be the one that receives the coinbase slice.
    #[tokio::test]
    async fn test_matured_block_pays_the_credited_tranche_keyset() {
        let coinbase = 2_500_000_000;
        let store = Arc::new(KeysetStore::new_in_memory());
        let config = KeysetLifecycleConfig {
            mock_coinbase_sats: Some(coinbase),
            ..test_config()
        };
        let manager = KeysetLifecycleManager::new(config, store, crate::config::default_tranches());
        let counter = Arc::new(std::sync::atomic::AtomicU64::new(100));
        let rotate_cb: RotateCallback = Box::new(move |_tranche| {
            let n = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Box::pin(async move { Ok(format!("keyset_rotated_{n}")) })
        });
        manager.set_rotate_callback(rotate_cb).await;
        manager
            .initialize_active_keysets("keyset0".to_string())
            .await
            .unwrap();

        manager
            .record_chain_tip(100, [0x01; 32], None)
            .await
            .unwrap();
        let (credited, _) = manager.record_issued_for_tranche(4, 500).await.unwrap();
        manager
            .handle_block_found([0xbb; 32], [0x01; 32], 100)
            .await
            .unwrap();
        manager
            .record_chain_tip(200, [0x02; 32], None)
            .await
            .unwrap();

        let all = manager.store.get_all().await;
        let cohort: Vec<&KeysetLifecycle> = all
            .iter()
            .filter(|lc| matches!(lc.state, KeysetState::Melting { .. }))
            .collect();
        assert_eq!(cohort.len(), 5, "the whole tranche cohort melts");

        let lc = manager.store.get(&credited).await.unwrap();
        assert_eq!(lc.total_issued_ehash, 500);
        let pool = manager.config.calculate_available_sats(coinbase);
        assert_eq!(
            melting_sats(&lc),
            pool,
            "sole claimant with issuance takes the pool"
        );
        let total: u64 = cohort.iter().map(|lc| melting_sats(lc)).sum();
        assert!(
            total <= pool,
            "slices {total} exceed the post-fee pool {pool}"
        );
    }

    #[tokio::test]
    async fn test_payout_with_no_issuance_carries_pool_forward() {
        let manager = test_manager_multi_tranche().await;
        manager
            .initialize_active_keysets("keyset0".to_string())
            .await
            .unwrap();
        let pool = manager.config.calculate_available_sats(1_000_000);

        // Round 1: nobody issued anything. The pool must not vanish.
        manager
            .handle_block_found([0x11; 32], [0; 32], 10)
            .await
            .unwrap();
        let round1 = calculating_ids(&manager.store.get_all().await);
        manager.distribute_payout(&round1, 1_000_000).await.unwrap();
        for id in &round1 {
            assert_eq!(melting_sats(&manager.store.get(id).await.unwrap()), 0);
        }
        assert_eq!(manager.store.get_payout_carryover().await.unwrap(), pool);

        // Round 2: one keyset issued. It is paid this pool plus the carry-over.
        let (credited, _) = manager.record_issued_for_tranche(2, 100).await.unwrap();
        manager
            .handle_block_found([0x22; 32], [0; 32], 11)
            .await
            .unwrap();
        let round2 = calculating_ids(&manager.store.get_all().await);
        manager.distribute_payout(&round2, 1_000_000).await.unwrap();

        assert_eq!(
            melting_sats(&manager.store.get(&credited).await.unwrap()),
            2 * pool
        );
        assert_eq!(manager.store.get_payout_carryover().await.unwrap(), 0);

        let paid: u64 = manager
            .store
            .get_melting()
            .await
            .iter()
            .map(melting_sats)
            .sum();
        assert!(
            paid <= 2 * pool,
            "Σ slices {paid} exceed Σ pools {}",
            2 * pool
        );
    }

    #[tokio::test]
    async fn test_payout_carries_rounding_remainder() {
        let manager = test_manager_multi_tranche().await;
        manager
            .initialize_active_keysets("keyset0".to_string())
            .await
            .unwrap();
        // Weighted claims 1 : 10 : 100 on 980 sats floor to 8 + 88 + 882 = 978.
        for tranche in 0..3 {
            manager.record_issued_for_tranche(tranche, 1).await.unwrap();
        }
        manager
            .handle_block_found([0x33; 32], [0; 32], 10)
            .await
            .unwrap();
        let cohort = calculating_ids(&manager.store.get_all().await);
        manager.distribute_payout(&cohort, 1_000).await.unwrap();

        let pool = manager.config.calculate_available_sats(1_000);
        let paid: u64 = manager
            .store
            .get_melting()
            .await
            .iter()
            .map(melting_sats)
            .sum();
        let carry = manager.store.get_payout_carryover().await.unwrap();
        assert_eq!(carry, 2, "this split leaves a remainder");
        assert_eq!(
            paid + carry,
            pool,
            "every pool sat is either paid or carried"
        );
    }

    // ---- Issuance vs rotation races ----

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn test_concurrent_issuance_and_block_found_lose_nothing() {
        use std::collections::HashMap;
        use std::sync::atomic::{AtomicU64, Ordering};

        let store = Arc::new(KeysetStore::new_in_memory());
        let manager = Arc::new(KeysetLifecycleManager::new(
            test_config(),
            store,
            crate::config::default_tranches(),
        ));
        // A rotation that yields widens the window between a keyset leaving
        // Active and its replacement appearing.
        let counter = Arc::new(AtomicU64::new(100));
        let rotate_cb: RotateCallback = Box::new(move |_tranche| {
            let counter = Arc::clone(&counter);
            Box::pin(async move {
                tokio::task::yield_now().await;
                let n = counter.fetch_add(1, Ordering::SeqCst);
                tokio::task::yield_now().await;
                Ok(format!("keyset_rotated_{n}"))
            })
        });
        manager.set_rotate_callback(rotate_cb).await;
        manager
            .initialize_active_keysets("keyset0".to_string())
            .await
            .unwrap();

        let mut credited: HashMap<KeysetId, u64> = HashMap::new();
        let mut recorded = 0u64;

        for round in 0..20u64 {
            let mut shares = Vec::new();
            for i in 0..50u64 {
                let manager = Arc::clone(&manager);
                shares.push(tokio::spawn(async move {
                    let amount = 1 + i % 7;
                    let tranche = (i % 5) as usize;
                    manager
                        .record_issued_for_tranche(tranche, amount)
                        .await
                        .map(|(id, _)| (id, amount))
                }));
            }
            let mut hash = [0u8; 32];
            hash[..8].copy_from_slice(&round.to_le_bytes());
            let block = {
                let manager = Arc::clone(&manager);
                tokio::spawn(async move { manager.handle_block_found(hash, [0; 32], round).await })
            };

            for share in shares {
                let (id, amount) = share
                    .await
                    .unwrap()
                    .expect("a tranche must always have an Active keyset to credit");
                *credited.entry(id).or_default() += amount;
                recorded += amount;
            }
            block.await.unwrap().unwrap();
        }

        let all = manager.store.get_all().await;
        let stored: u64 = all.iter().map(|lc| lc.total_issued_ehash).sum();
        assert_eq!(stored, recorded, "no issuance may be lost across rotations");
        for lc in &all {
            assert_eq!(
                lc.total_issued_ehash,
                credited.get(&lc.keyset_id).copied().unwrap_or(0),
                "keyset {} must hold exactly what was credited to it",
                lc.keyset_id
            );
        }
    }

    // ---- Height plausibility guard ----

    #[tokio::test]
    async fn test_implausible_height_jump_rejected() {
        let manager = test_manager().await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();

        // A legacy relative counter establishes the height space...
        manager.record_chain_tip(5, [0x01; 32], None).await.unwrap();

        // ...then a real mainnet height arrives. Accepting it would make
        // blocks_elapsed ~900k and instantly expire every Melting keyset.
        manager
            .record_chain_tip(900_000, [0x02; 32], None)
            .await
            .unwrap();

        assert_eq!(
            manager.store.current_height().await,
            5,
            "the jump must be refused"
        );
        assert!(manager.store.get_chain_tip(900_000).await.is_none());
    }

    #[tokio::test]
    async fn test_plausible_height_jump_accepted() {
        let manager = test_manager().await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();

        manager
            .record_chain_tip(800_000, [0x01; 32], None)
            .await
            .unwrap();
        // A two-week outage is within MAX_PLAUSIBLE_HEIGHT_JUMP.
        manager
            .record_chain_tip(800_000 + MAX_PLAUSIBLE_HEIGHT_JUMP, [0x02; 32], None)
            .await
            .unwrap();

        assert_eq!(
            manager.store.current_height().await,
            800_000 + MAX_PLAUSIBLE_HEIGHT_JUMP
        );
    }

    #[tokio::test]
    async fn test_unknown_height_skips_lifecycle_checks() {
        let manager = test_manager().await;
        manager
            .initialize_active_keysets("keyset1".to_string())
            .await
            .unwrap();
        manager
            .record_chain_tip(800_000, [0x01; 32], Some(N_BITS_EPOCH_A))
            .await
            .unwrap();

        // An older JDC that could not decode BIP34 sends HEIGHT_UNKNOWN.
        manager
            .record_chain_tip(HEIGHT_UNKNOWN, [0x02; 32], Some(N_BITS_EPOCH_B))
            .await
            .unwrap();

        assert_eq!(manager.store.current_height().await, 800_000);
        // In particular, it must not be read as a retarget at height 0.
        assert_eq!(
            manager.store.get_chain_epoch().await.unwrap(),
            Some((N_BITS_EPOCH_A, 800_000))
        );
    }

    #[tokio::test]
    async fn test_poll_chain_tip_without_rpc_is_noop() {
        let manager = test_manager().await;
        assert!(!manager.has_bitcoin_rpc());
        assert!(manager.poll_chain_tip().await.unwrap().is_none());
    }

    #[test]
    fn test_difficulty_from_n_bits() {
        // Difficulty-1 target.
        assert!((difficulty_from_n_bits(0x1d00_ffff) - 1.0).abs() < 1e-6);
        // A real mainnet epoch is far above 1.
        assert!(difficulty_from_n_bits(N_BITS_EPOCH_A) > 1e12);
        // Tightening nBits raises difficulty.
        assert!(difficulty_from_n_bits(N_BITS_EPOCH_B) > difficulty_from_n_bits(N_BITS_EPOCH_A));
        // An nBits that decodes to a zero target cannot be divided by.
        assert_eq!(difficulty_from_n_bits(0), 0.0);
    }

    #[tokio::test]
    async fn test_found_block_position_relative_to_recorded_tip() {
        // No node: dev/test placement relative to recorded tips.
        let manager = test_manager().await;
        let found = [0xf0; 32];
        // No tip at all: the height is unknown, never 0-as-a-real-height.
        assert_eq!(
            manager.found_block_position(&found).await,
            (HEIGHT_UNKNOWN, [0u8; 32])
        );

        manager
            .store
            .record_chain_tip(99, [0x99; 32], None, true)
            .await
            .unwrap();
        manager
            .store
            .record_chain_tip(100, [0xaa; 32], None, true)
            .await
            .unwrap();
        // Report before the tip that includes the block: the block extends the tip.
        assert_eq!(
            manager.found_block_position(&found).await,
            (101, [0xaa; 32])
        );

        // A tip naming the block itself was recorded first.
        manager
            .store
            .record_chain_tip(101, found, None, true)
            .await
            .unwrap();
        assert_eq!(
            manager.found_block_position(&found).await,
            (101, [0xaa; 32])
        );
    }

    #[tokio::test]
    async fn test_unknown_height_without_node_never_matures() {
        let mut config = test_config();
        config.mock_coinbase_sats = Some(1_000_000);
        config.coinbase_maturity_blocks = 5;
        let manager = node_manager_with(config, None).await;
        manager.record_issued(500_000).await.unwrap();

        // Found before any tip was recorded.
        let found = [0xf0; 32];
        let (height, prev) = manager.found_block_position(&found).await;
        manager
            .handle_block_found(found, prev, height)
            .await
            .unwrap();

        // The old fallback recorded height 0, so this tip was 900k
        // "confirmations" and paid the mock coinbase at once.
        manager
            .record_chain_tip(900_000, [0x01; 32], None)
            .await
            .unwrap();
        manager.run_maintenance().await.unwrap();
        assert_eq!(calculating_ids(&manager.store.get_all().await).len(), 1);
    }

    // ---- Chain tracking against the node ----

    /// A scripted [`BitcoinNode`]: one best chain of synthetic blocks, a set of
    /// blocks reorged off it, and an outage switch.
    struct MockNode {
        /// Height of `chain[0]`.
        base: u64,
        chain: std::sync::Mutex<Vec<[u8; 32]>>,
        stale: std::sync::Mutex<HashMap<[u8; 32], u64>>,
        down: std::sync::atomic::AtomicBool,
    }

    const MOCK_N_BITS: u32 = 0x207f_ffff;

    fn mock_hash(branch: u8, height: u64) -> [u8; 32] {
        let mut h = [branch; 32];
        h[..8].copy_from_slice(&height.to_le_bytes());
        h
    }

    impl MockNode {
        /// A chain from `base` up to `tip` on branch `0xa0`.
        fn new(base: u64, tip: u64) -> Arc<Self> {
            Arc::new(Self {
                base,
                chain: std::sync::Mutex::new((base..=tip).map(|h| mock_hash(0xa0, h)).collect()),
                stale: Default::default(),
                down: Default::default(),
            })
        }

        fn tip_height(&self) -> u64 {
            self.base + self.chain.lock().unwrap().len() as u64 - 1
        }

        fn hash_at(&self, height: u64) -> [u8; 32] {
            self.chain.lock().unwrap()[(height - self.base) as usize]
        }

        /// Append a specific block (e.g. one a miner just found).
        fn push(&self, hash: [u8; 32]) {
            self.chain.lock().unwrap().push(hash);
        }

        /// Mine `n` blocks on `branch`.
        fn mine(&self, n: u64, branch: u8) {
            for _ in 0..n {
                let next = self.tip_height() + 1;
                self.push(mock_hash(branch, next));
            }
        }

        /// Disconnect every block above `height`.
        fn reorg_to(&self, height: u64) {
            let mut chain = self.chain.lock().unwrap();
            let keep = (height - self.base + 1) as usize;
            let mut stale = self.stale.lock().unwrap();
            for (i, h) in chain.drain(keep..).enumerate() {
                stale.insert(h, height + 1 + i as u64);
            }
        }

        fn set_down(&self, down: bool) {
            self.down.store(down, std::sync::atomic::Ordering::SeqCst);
        }

        fn check_up(&self) -> Result<(), BitcoinRpcError> {
            if self.down.load(std::sync::atomic::Ordering::SeqCst) {
                Err(BitcoinRpcError::Connection("node down".into()))
            } else {
                Ok(())
            }
        }
    }

    impl BitcoinNode for MockNode {
        fn get_chain_tip_info(&self) -> Result<ChainTipInfo, BitcoinRpcError> {
            self.check_up()?;
            let height = self.tip_height();
            Ok(ChainTipInfo {
                height,
                block_hash: self.hash_at(height),
                n_bits: MOCK_N_BITS,
                difficulty: 1.0,
            })
        }

        fn get_block_count(&self) -> Result<u64, BitcoinRpcError> {
            self.check_up()?;
            Ok(self.tip_height())
        }

        fn get_block_position(
            &self,
            block_hash: &[u8; 32],
        ) -> Result<Option<BlockPosition>, BitcoinRpcError> {
            self.check_up()?;
            let chain = self.chain.lock().unwrap();
            if let Some(i) = chain.iter().position(|h| h == block_hash) {
                return Ok(Some(BlockPosition {
                    height: self.base + i as u64,
                    prev_hash: i.checked_sub(1).map(|p| chain[p]),
                    confirmations: (chain.len() - i) as i32,
                }));
            }
            Ok(self
                .stale
                .lock()
                .unwrap()
                .get(block_hash)
                .map(|&height| BlockPosition {
                    height,
                    prev_hash: None,
                    confirmations: -1,
                }))
        }

        fn get_coinbase_value(&self, _block_hash: &[u8; 32]) -> Result<u64, BitcoinRpcError> {
            self.check_up()?;
            Ok(5_000_000_000)
        }
    }

    /// Single-tranche manager with an active keyset and a rotate callback,
    /// optionally backed by `node`.
    async fn node_manager_with(
        config: KeysetLifecycleConfig,
        node: Option<Arc<MockNode>>,
    ) -> KeysetLifecycleManager {
        use std::sync::atomic::{AtomicU64, Ordering};
        let store = Arc::new(KeysetStore::new_in_memory());
        let manager = match node {
            Some(node) => {
                KeysetLifecycleManager::with_bitcoin_node(config, store, single_tranche(), node)
            }
            None => KeysetLifecycleManager::new(config, store, single_tranche()),
        };
        let counter = Arc::new(AtomicU64::new(1));
        let rotate_cb: RotateCallback = Box::new(move |_tranche| {
            let counter = Arc::clone(&counter);
            Box::pin(async move {
                Ok(format!(
                    "rotated_{}",
                    counter.fetch_add(1, Ordering::SeqCst)
                ))
            })
        });
        manager.set_rotate_callback(rotate_cb).await;
        manager
            .initialize_active_keysets("keyset0".to_string())
            .await
            .unwrap();
        manager
    }

    async fn node_manager(node: &Arc<MockNode>) -> KeysetLifecycleManager {
        node_manager_with(test_config(), Some(Arc::clone(node))).await
    }

    fn block_found_position(lc: &KeysetLifecycle) -> (u64, [u8; 32]) {
        match &lc.state {
            KeysetState::Calculating {
                trigger:
                    PayoutTrigger::BlockFound {
                        found_at_height,
                        prev_hash,
                        ..
                    },
                ..
            } => (*found_at_height, *prev_hash),
            other => panic!("expected Calculating(BlockFound), got {}", other.name()),
        }
    }

    #[tokio::test]
    async fn test_found_block_height_comes_from_node_not_lagging_tips() {
        // The node is at 1000 and the found block is its tip. The mint missed
        // the last ten tips (JDC was down), so tip + 1 would say 991.
        let node = MockNode::new(900, 1000);
        let manager = node_manager(&node).await;
        manager
            .record_chain_tip(990, node.hash_at(990), None)
            .await
            .unwrap();
        manager.record_issued(500_000).await.unwrap();

        let found = node.hash_at(1000);
        let (height, prev) = manager.found_block_position(&found).await;
        assert_eq!((height, prev), (1000, node.hash_at(999)));
        manager
            .handle_block_found(found, prev, height)
            .await
            .unwrap();

        // 99 blocks on top per the node. JDC now reports the node's real tip,
        // 1099: tip arithmetic from 991 says 108 and would pay out early.
        node.mine(99, 0xa0);
        manager
            .record_chain_tip(1099, node.hash_at(1099), None)
            .await
            .unwrap();
        manager.run_maintenance().await.unwrap();
        let all = manager.store.get_all().await;
        assert_eq!(
            calculating_ids(&all).len(),
            1,
            "matured on local tip arithmetic"
        );

        // The 100th block on top, per the node, matures it.
        node.mine(1, 0xa0);
        manager.poll_chain_tip().await.unwrap();
        let lc = manager.store.get(&"keyset0".to_string()).await.unwrap();
        let KeysetState::Melting {
            entered_at_height, ..
        } = lc.state
        else {
            panic!("expected Melting, got {}", lc.state.name());
        };
        assert_eq!(entered_at_height, 1100);
        assert_eq!(manager.store.current_height().await, 1100);

        // The expiry clock is the node's height too: a peer running the tip
        // ahead cannot expire the melt window (10 blocks in test_config).
        manager
            .record_chain_tip(1100 + MAX_PLAUSIBLE_HEIGHT_JUMP, [0x13; 32], None)
            .await
            .unwrap();
        assert!(manager.check_expiry().await.unwrap().is_empty());
        node.mine(10, 0xa0);
        assert_eq!(
            manager.check_expiry().await.unwrap(),
            vec!["keyset0".to_string()]
        );
    }

    #[tokio::test]
    async fn test_block_found_before_node_has_it_waits_then_backfills() {
        // No tip recorded yet, and the found block has not reached the node.
        let node = MockNode::new(900_000, 900_000);
        let manager = node_manager(&node).await;
        manager.record_issued(500_000).await.unwrap();

        let found = mock_hash(0xf0, 900_001);
        let (height, prev) = manager.found_block_position(&found).await;
        assert_eq!((height, prev), (HEIGHT_UNKNOWN, [0u8; 32]));
        manager
            .handle_block_found(found, prev, height)
            .await
            .unwrap();

        // The node accepts the block and JDC reports it as the new tip. With
        // the old height-0 fallback this tip was 900k confirmations and paid
        // out at once. Now the node's answer fills in the block's height and
        // parent, and counting starts from there.
        node.push(found);
        manager
            .record_chain_tip(900_001, found, None)
            .await
            .unwrap();
        let lc = manager.store.get(&"keyset0".to_string()).await.unwrap();
        assert_eq!(block_found_position(&lc), (900_001, node.hash_at(900_000)));

        node.mine(99, 0xa0);
        manager.run_maintenance().await.unwrap();
        assert!(manager
            .store
            .get(&"keyset0".to_string())
            .await
            .unwrap()
            .state
            .is_calculating());
        node.mine(1, 0xa0);
        manager.run_maintenance().await.unwrap();
        assert!(manager
            .store
            .get(&"keyset0".to_string())
            .await
            .unwrap()
            .state
            .is_melting());
    }

    #[tokio::test]
    async fn test_node_unavailable_defers_maturity_and_expiry() {
        let node = MockNode::new(1000, 1000);
        let manager = node_manager(&node).await;
        manager.record_issued(500_000).await.unwrap();
        node.set_down(true);

        let found = mock_hash(0xf0, 1001);
        let (height, prev) = manager.found_block_position(&found).await;
        assert_eq!(height, HEIGHT_UNKNOWN);
        manager
            .handle_block_found(found, prev, height)
            .await
            .unwrap();

        // The block is deep on the node, but the node cannot be asked: no
        // tip arithmetic stands in for it.
        node.push(found);
        node.mine(150, 0xa0);
        manager
            .record_chain_tip(1151, node.hash_at(1151), None)
            .await
            .unwrap();
        manager.run_maintenance().await.unwrap();
        assert!(manager.check_expiry().await.unwrap().is_empty());
        let lc = manager.store.get(&"keyset0".to_string()).await.unwrap();
        assert_eq!(block_found_position(&lc), (HEIGHT_UNKNOWN, [0u8; 32]));

        // Back up: the next check places the block and pays it.
        node.set_down(false);
        manager.run_maintenance().await.unwrap();
        assert!(manager
            .store
            .get(&"keyset0".to_string())
            .await
            .unwrap()
            .state
            .is_melting());
    }

    #[tokio::test]
    async fn test_reorg_to_lower_height_drops_stale_tips() {
        let manager = test_manager().await;
        for h in 100..=102 {
            manager
                .record_chain_tip(h, mock_hash(0xa0, h), None)
                .await
                .unwrap();
        }
        assert_eq!(manager.store.current_height().await, 102);

        // A late, lower tip on the same chain is not a reorg: keep what we have.
        manager
            .record_chain_tip(101, mock_hash(0xa0, 101), None)
            .await
            .unwrap();
        assert_eq!(manager.store.current_height().await, 102);

        // A different block at 101: 102 was on the abandoned branch.
        manager
            .record_chain_tip(101, mock_hash(0xb0, 101), None)
            .await
            .unwrap();
        assert_eq!(manager.store.current_height().await, 101);
        assert!(manager.store.get_chain_tip(102).await.is_none());
        assert_eq!(
            manager.latest_chain_tip().await,
            Some((101, mock_hash(0xb0, 101)))
        );

        // #16: a block found now is placed on the new branch, not on the
        // orphaned 102.
        assert_eq!(
            manager.found_block_position(&[0xf0; 32]).await,
            (102, mock_hash(0xb0, 101))
        );
    }

    #[tokio::test]
    async fn test_node_poll_after_reorg_to_lower_height_drops_stale_tips() {
        // invalidateblock-style reorg: the node goes back to 100 with no
        // competing block at 101 yet, so no peer tip contradicts the old rows.
        let node = MockNode::new(90, 102);
        let manager = node_manager(&node).await;
        for h in 100..=102 {
            manager
                .record_chain_tip(h, node.hash_at(h), None)
                .await
                .unwrap();
        }
        node.reorg_to(100);
        manager.poll_chain_tip().await.unwrap();
        assert_eq!(manager.store.current_height().await, 100);
        assert_eq!(
            manager.latest_chain_tip().await,
            Some((100, node.hash_at(100)))
        );

        // A block found on top of the new tip gets the node's height and
        // parent, not stale 102 + 1 with the orphaned 102 as parent.
        let found = mock_hash(0xb0, 101);
        node.push(found);
        assert_eq!(
            manager.found_block_position(&found).await,
            (101, node.hash_at(100))
        );
    }

    fn melting_entered_at(lc: &KeysetLifecycle) -> u64 {
        match &lc.state {
            KeysetState::Melting {
                entered_at_height, ..
            } => *entered_at_height,
            other => panic!("expected Melting, got {}", other.name()),
        }
    }

    #[tokio::test]
    async fn test_peer_fork_claim_cannot_lower_height_or_expire_payout() {
        let node = MockNode::new(900, 1000);
        let manager = node_manager(&node).await;
        for h in 998..=1000 {
            manager
                .record_chain_tip(h, node.hash_at(h), None)
                .await
                .unwrap();
        }
        manager.record_issued(500_000).await.unwrap();
        let found = mock_hash(0xf0, 1001);
        node.push(found);
        let (height, prev) = manager.found_block_position(&found).await;
        manager
            .handle_block_found(found, prev, height)
            .await
            .unwrap();
        node.mine(100, 0xa0);

        // An unauthenticated peer claims a fork at height 1: a tip, then a
        // different block at the same height.
        manager.record_chain_tip(1, [0x01; 32], None).await.unwrap();
        manager.record_chain_tip(1, [0x02; 32], None).await.unwrap();
        assert_eq!(
            manager.store.current_height().await,
            1000,
            "a peer tip must not truncate the recorded tips"
        );

        // The cohort matures on the node's count; its melt window starts at
        // the node's height, the clock check_expiry counts on.
        manager.run_maintenance().await.unwrap();
        let lc = manager.store.get(&"keyset0".to_string()).await.unwrap();
        assert_eq!(melting_entered_at(&lc), 1101);
        manager.run_maintenance().await.unwrap();
        assert!(manager
            .store
            .get(&"keyset0".to_string())
            .await
            .unwrap()
            .state
            .is_melting());
    }

    #[tokio::test]
    async fn test_payout_after_long_gap_uses_node_height_and_node_resyncs_tips() {
        // Recorded tips stopped at 100; the node is now far past the
        // plausibility window.
        let node = MockNode::new(100, 100 + 3 * MAX_PLAUSIBLE_HEIGHT_JUMP);
        let tip = node.tip_height();
        let manager = node_manager(&node).await;
        manager
            .record_chain_tip(100, node.hash_at(100), None)
            .await
            .unwrap();
        // A peer's real tip is still refused as a jump.
        manager
            .record_chain_tip(tip, node.hash_at(tip), None)
            .await
            .unwrap();
        assert_eq!(manager.store.current_height().await, 100);

        manager.record_issued(500_000).await.unwrap();
        manager.handle_ln_payment([7; 32], 10_000).await.unwrap();
        let lc = manager.store.get(&"keyset0".to_string()).await.unwrap();
        assert_eq!(
            melting_entered_at(&lc),
            tip,
            "window starts at the node's height"
        );
        assert!(manager.check_expiry().await.unwrap().is_empty());

        // The node's own tip is authoritative and is not refused as a jump.
        manager.poll_chain_tip().await.unwrap();
        assert_eq!(manager.store.current_height().await, tip);
    }

    #[tokio::test]
    async fn test_block_payout_waits_for_node_height() {
        let node = MockNode::new(900, 1000);
        let manager = node_manager(&node).await;
        manager.record_issued(500_000).await.unwrap();
        let found = node.hash_at(1000);
        manager
            .handle_block_found(found, node.hash_at(999), 1000)
            .await
            .unwrap();
        let ids = vec!["keyset0".to_string()];

        // No node height, no payout: it is retried rather than anchored on
        // the recorded tips.
        node.set_down(true);
        assert!(manager.distribute_payout(&ids, 1_000_000).await.is_err());
        assert!(manager
            .store
            .get(&ids[0])
            .await
            .unwrap()
            .state
            .is_calculating());
        node.set_down(false);
        manager.distribute_payout(&ids, 1_000_000).await.unwrap();
        let lc = manager.store.get(&ids[0]).await.unwrap();
        assert_eq!(melting_entered_at(&lc), 1000);
    }

    #[tokio::test]
    async fn test_reorged_out_block_is_not_matured() {
        let node = MockNode::new(1000, 1000);
        let manager = node_manager(&node).await;
        manager.record_issued(500_000).await.unwrap();
        let found = mock_hash(0xf0, 1001);
        node.push(found);
        let (height, prev) = manager.found_block_position(&found).await;
        manager
            .handle_block_found(found, prev, height)
            .await
            .unwrap();

        // Reorged out and replaced by a longer branch well past maturity.
        node.reorg_to(1000);
        node.mine(150, 0xb0);
        manager.poll_chain_tip().await.unwrap();
        let lc = manager.store.get(&"keyset0".to_string()).await.unwrap();
        assert!(
            matches!(lc.state, KeysetState::Orphaned { .. }),
            "got {}",
            lc.state.name()
        );
        assert!(manager.store.get_melting().await.is_empty());
    }

    // ---- Tranche units: per-unit rotation, supply basis, reconciliation ----

    /// [`SupplySource`] stub: fixed supplies, or a read failure.
    #[derive(Default)]
    struct StubSupply {
        supplies: std::sync::Mutex<HashMap<KeysetId, u64>>,
        fail: std::sync::atomic::AtomicBool,
    }

    impl StubSupply {
        fn set(&self, id: &str, supply: u64) {
            self.supplies.lock().unwrap().insert(id.to_string(), supply);
        }
    }

    #[async_trait::async_trait]
    impl SupplySource for StubSupply {
        async fn outstanding(&self, ids: &[KeysetId]) -> Result<HashMap<KeysetId, u64>, String> {
            if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
                return Err("supply unavailable".to_string());
            }
            let supplies = self.supplies.lock().unwrap();
            Ok(ids
                .iter()
                .map(|id| (id.clone(), supplies.get(id).copied().unwrap_or(0)))
                .collect())
        }
    }

    fn tranches_with_weights(weights: &[u64]) -> Vec<TrancheConfig> {
        let mut floor = 1e-10;
        weights
            .iter()
            .enumerate()
            .map(|(i, weight)| {
                let ceiling = if i + 1 == weights.len() {
                    1.0
                } else {
                    floor * 10.0
                };
                let t = TrancheConfig {
                    floor,
                    ceiling,
                    base_reward: 10,
                    weight: *weight,
                };
                floor = ceiling;
                t
            })
            .collect()
    }

    /// A manager whose rotate callback records the tranche it was asked to
    /// rotate and returns `t{tranche}_{n}`.
    async fn unit_manager(
        tranches: Vec<TrancheConfig>,
    ) -> (
        KeysetLifecycleManager,
        Arc<std::sync::Mutex<Vec<usize>>>,
        Arc<StubSupply>,
    ) {
        use std::sync::atomic::{AtomicU64, Ordering};
        let store = Arc::new(KeysetStore::new_in_memory());
        let manager = KeysetLifecycleManager::new(test_config(), store, tranches);
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let counter = Arc::new(AtomicU64::new(0));
        let calls_cb = Arc::clone(&calls);
        let rotate_cb: RotateCallback = Box::new(move |tranche| {
            calls_cb.lock().unwrap().push(tranche);
            let n = counter.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move { Ok(format!("t{tranche}_{n}")) })
        });
        manager.set_rotate_callback(rotate_cb).await;
        let supply = Arc::new(StubSupply::default());
        manager
            .set_supply_source(Arc::clone(&supply) as Arc<dyn SupplySource>)
            .await;
        (manager, calls, supply)
    }

    /// Adopt `t{i}_init` as the Active keyset of every tranche.
    async fn adopt_initial(manager: &KeysetLifecycleManager) -> Vec<KeysetId> {
        let cdk: HashMap<usize, KeysetId> = (0..manager.tranches().len())
            .map(|i| (i, format!("t{i}_init")))
            .collect();
        manager.reconcile_units(&cdk).await.unwrap()
    }

    #[tokio::test]
    async fn test_block_found_rotates_every_tranche_unit_in_order() {
        let (manager, calls, _) = unit_manager(crate::config::default_tranches()).await;
        adopt_initial(&manager).await;
        assert!(calls.lock().unwrap().is_empty(), "adoption must not rotate");

        manager
            .handle_block_found([1; 32], [0; 32], 10)
            .await
            .unwrap();

        assert_eq!(*calls.lock().unwrap(), vec![0, 1, 2, 3, 4]);
        for i in 0..5 {
            let active = manager.store.get_active_for_tranche(i).await.unwrap();
            assert!(
                active.keyset_id.starts_with(&format!("t{i}_")),
                "tranche {i} got {}",
                active.keyset_id
            );
            assert_eq!(active.unit, format!("ehash-t{i}"));
            let old = manager.store.get(&format!("t{i}_init")).await.unwrap();
            assert!(old.state.is_calculating());
        }
    }

    /// The payout basis is the signed supply, not the share-time credit: a
    /// keyset credited but never minted on gets nothing, and the ratio row
    /// records the supply.
    #[tokio::test]
    async fn test_payout_is_sized_by_signed_supply() {
        let (manager, _, supply) = unit_manager(tranches_with_weights(&[1, 10])).await;
        adopt_initial(&manager).await;
        manager.record_issued_for_tranche(0, 1_000).await.unwrap();
        supply.set("t0_init", 0);
        supply.set("t1_init", 500);

        manager.handle_ln_payment([2; 32], 10_000).await.unwrap();

        let pool = manager.config.calculate_available_sats(10_000);
        let t0 = manager.store.get(&"t0_init".to_string()).await.unwrap();
        let t1 = manager.store.get(&"t1_init".to_string()).await.unwrap();
        assert_eq!(
            melting_sats(&t0),
            0,
            "credited but unsigned supply is not paid"
        );
        assert_eq!(melting_sats(&t1), pool);
        match t1.state {
            KeysetState::Melting {
                total_ehash,
                ehash_to_sat_ratio,
                ..
            } => {
                assert_eq!(total_ehash, 500);
                assert!((ehash_to_sat_ratio - pool as f64 / 500.0).abs() < 1e-9);
            }
            other => panic!("expected Melting, got {}", other.name()),
        }
        assert_eq!(
            t0.total_issued_ehash, 1_000,
            "the credit is kept for display"
        );
    }

    /// LN supplies are read before anything moves: a failed read leaves the
    /// cohort Active and rotates nothing.
    #[tokio::test]
    async fn test_ln_payment_supply_failure_moves_nothing() {
        let (manager, calls, supply) = unit_manager(tranches_with_weights(&[1, 10])).await;
        adopt_initial(&manager).await;
        supply.fail.store(true, std::sync::atomic::Ordering::SeqCst);

        let result = manager.handle_ln_payment([3; 32], 10_000).await;

        assert!(
            matches!(result, Err(ManagerError::SupplyReadFailed(_))),
            "{result:?}"
        );
        assert!(calls.lock().unwrap().is_empty());
        for i in 0..2 {
            let lc = manager.store.get(&format!("t{i}_init")).await.unwrap();
            assert!(lc.state.is_active(), "tranche {i} moved on a failed read");
        }
        assert_eq!(manager.store.get_payout_carryover().await.unwrap(), 0);
    }

    /// Retarget rotates a tranche that has signed supply even with no credit
    /// (a quote credited last epoch, minted this one), and leaves an empty
    /// tranche Active.
    #[tokio::test]
    async fn test_retarget_rotates_tranche_with_outstanding_supply() {
        let (manager, calls, supply) = unit_manager(tranches_with_weights(&[1, 10, 100])).await;
        adopt_initial(&manager).await;
        supply.set("t1_init", 9);
        manager.record_issued_for_tranche(2, 4).await.unwrap();

        manager.handle_difficulty_retarget(2016, 1.0).await.unwrap();

        assert_eq!(*calls.lock().unwrap(), vec![1, 2]);
        assert!(manager
            .store
            .get(&"t0_init".to_string())
            .await
            .unwrap()
            .state
            .is_active());
        let bucket = manager.store.get_orphan_bucket().await;
        assert!(bucket.contains(&"t1_init".to_string()));
        assert!(bucket.contains(&"t2_init".to_string()));
    }

    /// Minimal xorshift, so the property test needs no extra dependency.
    struct XorShift(u64);

    impl XorShift {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// C2 and no over-issuance, across randomized cohorts: weights, supplies,
    /// orphan buckets (including a bucketed keyset also named in the
    /// trigger), and carry-over. Every claimant gets exactly one slice, the
    /// slices sum to at most the pool, and per unit `sum(ratio * S) <= pool`.
    #[tokio::test]
    async fn test_payout_split_property_c2_and_no_over_issuance() {
        let mut rng = XorShift(0x9e37_79b9_7f4a_7c15);
        for round in 0..200 {
            let n = 1 + rng.below(6) as usize;
            let weights: Vec<u64> = (0..n).map(|_| 1 + rng.below(10_000)).collect();
            let (manager, _, supply) = unit_manager(tranches_with_weights(&weights)).await;

            // The cohort: one Calculating keyset per tranche.
            let mut trigger = Vec::new();
            for i in 0..n {
                let id = format!("c{round}_{i}");
                let mut lc = KeysetLifecycle::new_active(id.clone(), i);
                lc.transition_to_calculating_block([7; 32], [0; 32], 10)
                    .unwrap();
                manager.store.upsert(lc).await.unwrap();
                supply.set(&id, rng.below(3) * rng.below(1_000_000));
                trigger.push(id);
            }
            // Bucketed keysets from earlier rounds, in random tranches.
            for j in 0..rng.below(4) {
                let tranche = rng.below(n as u64) as usize;
                let id = format!("b{round}_{j}");
                let mut lc = KeysetLifecycle::new_active(id.clone(), tranche);
                lc.transition_to_calculating_difficulty_retarget(2016, 1.0)
                    .unwrap();
                manager.store.upsert(lc).await.unwrap();
                manager
                    .store
                    .add_to_orphan_bucket_for_tranche(id.clone(), tranche)
                    .await
                    .unwrap();
                supply.set(&id, rng.below(1_000_000));
            }
            // A bucketed keyset also named in the trigger must not be paid twice.
            let bucket = manager.store.get_orphan_bucket().await;
            if let Some(dup) = bucket.first() {
                trigger.push(dup.clone());
            }
            let carry_in = rng.below(50_000);
            manager.store.set_payout_carryover(carry_in).await.unwrap();
            let payout = rng.below(10_000_000);
            let pool = manager.config.calculate_available_sats(payout) + carry_in;

            manager.distribute_payout(&trigger, payout).await.unwrap();

            let mut claimants: Vec<KeysetId> = trigger.clone();
            claimants.extend(bucket.iter().cloned());
            claimants.sort();
            claimants.dedup();
            let melting = manager.store.get_melting().await;
            let mut melting_ids: Vec<KeysetId> =
                melting.iter().map(|lc| lc.keyset_id.clone()).collect();
            melting_ids.sort();
            assert_eq!(
                melting_ids, claimants,
                "round {round}: each claimant melts exactly once"
            );

            let paid: u64 = melting.iter().map(melting_sats).sum();
            let carry_out = manager.store.get_payout_carryover().await.unwrap();
            assert!(
                paid <= pool,
                "round {round}: slices {paid} exceed pool {pool}"
            );
            assert_eq!(
                paid + carry_out,
                pool,
                "round {round}: every sat is paid or carried"
            );

            let mut per_unit: HashMap<usize, f64> = HashMap::new();
            for lc in &melting {
                if let KeysetState::Melting {
                    ehash_to_sat_ratio,
                    total_ehash,
                    available_sats,
                    ..
                } = lc.state
                {
                    let backed = ehash_to_sat_ratio * total_ehash as f64;
                    assert!(
                        backed <= available_sats as f64 + 1e-6,
                        "round {round}: {} over-backed",
                        lc.keyset_id
                    );
                    *per_unit.entry(lc.tranche_index).or_default() += backed;
                }
            }
            let issued: f64 = per_unit.values().sum();
            assert!(
                issued <= pool as f64 + 1e-6,
                "round {round}: sum(ratio*S) {issued} > pool {pool}"
            );
            assert!(manager.store.get_orphan_bucket().await.is_empty());
        }
    }

    /// Reconciliation after the crash windows of a rotation, and a no-op on
    /// a consistent restart.
    #[tokio::test]
    async fn test_reconcile_units_repairs_crash_windows() {
        let (manager, calls, _) = unit_manager(tranches_with_weights(&[1, 10, 100, 1000])).await;
        adopt_initial(&manager).await;

        // Tranche 0: CDK rotated, lifecycle write lost -> adopt CDK's keyset.
        let mut lc = manager.store.get(&"t0_init".to_string()).await.unwrap();
        lc.transition_to_calculating_block([1; 32], [0; 32], 5)
            .unwrap();
        manager.store.update(lc).await.unwrap();
        // Tranche 1: transitioned, CDK never rotated -> rotate.
        let mut lc = manager.store.get(&"t1_init".to_string()).await.unwrap();
        lc.transition_to_calculating_block([1; 32], [0; 32], 5)
            .unwrap();
        manager.store.update(lc).await.unwrap();
        // Tranche 2: Active row CDK no longer signs on -> retire and adopt.
        // Tranche 3: consistent.
        let cdk: HashMap<usize, KeysetId> = [
            (0, "t0_cdk".to_string()),
            (1, "t1_init".to_string()),
            (2, "t2_cdk".to_string()),
            (3, "t3_init".to_string()),
        ]
        .into();

        let adopted = manager.reconcile_units(&cdk).await.unwrap();

        assert_eq!(*calls.lock().unwrap(), vec![1], "only tranche 1 rotates");
        assert_eq!(adopted.len(), 3);
        assert_eq!(
            manager
                .store
                .get_active_for_tranche(0)
                .await
                .unwrap()
                .keyset_id,
            "t0_cdk"
        );
        assert!(manager
            .store
            .get_active_for_tranche(1)
            .await
            .unwrap()
            .keyset_id
            .starts_with("t1_"));
        assert_eq!(
            manager
                .store
                .get_active_for_tranche(2)
                .await
                .unwrap()
                .keyset_id,
            "t2_cdk"
        );
        assert_eq!(
            manager
                .store
                .get_active_for_tranche(3)
                .await
                .unwrap()
                .keyset_id,
            "t3_init"
        );
        let retired = manager.store.get(&"t2_init".to_string()).await.unwrap();
        assert!(matches!(
            retired.state,
            KeysetState::Calculating {
                trigger: PayoutTrigger::UnitMigration { .. },
                ..
            }
        ));
        assert_eq!(
            manager.store.get_orphan_bucket_for_tranche(2).await,
            vec!["t2_init".to_string()]
        );
        assert_eq!(
            manager.store.get_all_active().await.len(),
            4,
            "one Active row per tranche"
        );

        // A consistent restart changes nothing.
        let mut cdk = HashMap::new();
        for i in 0..4 {
            cdk.insert(
                i,
                manager
                    .store
                    .get_active_for_tranche(i)
                    .await
                    .unwrap()
                    .keyset_id,
            );
        }
        assert!(manager.reconcile_units(&cdk).await.unwrap().is_empty());
        assert_eq!(calls.lock().unwrap().len(), 1);
    }

    /// The legacy migration runs once, bucket-forwards Active legacy rows in
    /// their tranche, leaves other states alone, and legacy rows never join
    /// a cohort.
    #[tokio::test]
    async fn test_legacy_migration_runs_once() {
        let (manager, calls, _) = unit_manager(tranches_with_weights(&[1, 10])).await;
        for (id, tranche) in [("legacy0", 0), ("legacy1", 1)] {
            let mut lc = KeysetLifecycle::new_active(id.to_string(), tranche);
            lc.unit = crate::keyset::LEGACY_UNIT.to_string();
            manager.store.upsert(lc).await.unwrap();
        }
        let mut melting = KeysetLifecycle::new_active("legacy_melting".to_string(), 1);
        melting.unit = crate::keyset::LEGACY_UNIT.to_string();
        melting.transition_to_calculating_ln([4; 32], 1).unwrap();
        melting
            .transition_to_melting(0.5, 10, 20, 1, vec![], 0)
            .unwrap();
        manager.store.upsert(melting).await.unwrap();

        let migrated = manager.migrate_legacy_units().await.unwrap().unwrap();
        assert_eq!(migrated.len(), 2);
        assert_eq!(
            manager.migrate_legacy_units().await.unwrap(),
            None,
            "second run is a no-op"
        );

        assert_eq!(
            manager.store.get_orphan_bucket_for_tranche(0).await,
            vec!["legacy0".to_string()]
        );
        assert_eq!(
            manager.store.get_orphan_bucket_for_tranche(1).await,
            vec!["legacy1".to_string()]
        );
        assert!(manager
            .store
            .get(&"legacy_melting".to_string())
            .await
            .unwrap()
            .state
            .is_melting());

        adopt_initial(&manager).await;
        manager
            .handle_block_found([5; 32], [0; 32], 20)
            .await
            .unwrap();
        assert_eq!(
            *calls.lock().unwrap(),
            vec![0, 1],
            "legacy rows are not rotated"
        );
    }

    #[tokio::test]
    async fn test_tranche_config_cannot_drop_a_live_tranche() {
        let (manager, _, _) = unit_manager(tranches_with_weights(&[1, 10])).await;
        manager.validate_tranche_config().await.unwrap();

        let mut lc = KeysetLifecycle::new_active("t3_old".to_string(), 3);
        manager.store.upsert(lc.clone()).await.unwrap();
        assert!(matches!(
            manager.validate_tranche_config().await,
            Err(ManagerError::TrancheConfigShrunk {
                configured: 2,
                needed: 4
            })
        ));

        lc.state = KeysetState::Expired {
            expired_at: 1,
            unredeemed_ehash: 0,
            unredeemed_sats: 0,
        };
        manager.store.update(lc).await.unwrap();
        manager.validate_tranche_config().await.unwrap();
    }
}
