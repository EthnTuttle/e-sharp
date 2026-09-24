//! Quote management for ehash ecash tokens.
//!
//! This module wraps `EhashCdkMint` to provide share processing with
//! duplicate detection and quote queries for the NUT-28 endpoint.

use crate::config::{MintConfig, TrancheConfig};
use crate::error::{Error, Result};
use crate::keyset::KeysetLifecycleManager;
use crate::mint::amount::calculate_ehash_amount;
use crate::mint::cdk_mint::EhashCdkMint;
use crate::mint::epoch::{EpochEntry, ShareEpochAccumulator, SubFloorAccumulator};
use crate::sv2::listener::ShareReportData;

use cdk::mint::Mint;
use cdk::nuts::{MintQuoteState, PublicKey as CdkPublicKey};
use cdk_common::mint::MintQuote;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;
use tracing::{debug, warn};

/// Status of a quote (mirrors CDK MintQuoteState for our API).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteStatus {
    /// Quote created and paid (ready for redemption)
    Paid,
    /// Quote has been redeemed (tokens issued)
    Issued,
    /// Quote is pending payment
    Unpaid,
}

impl std::fmt::Display for QuoteStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QuoteStatus::Paid => write!(f, "PAID"),
            QuoteStatus::Issued => write!(f, "ISSUED"),
            QuoteStatus::Unpaid => write!(f, "UNPAID"),
        }
    }
}

/// A record of a created quote (simplified view of CDK MintQuote).
#[derive(Debug, Clone)]
pub struct QuoteRecord {
    /// Unique quote ID
    pub quote_id: String,
    /// Miner's pubkey (33 bytes, hex encoded)
    pub pubkey_hex: String,
    /// Amount in ehash tokens
    pub amount: u64,
    /// Unix timestamp when quote was created
    pub created_at: u64,
    /// Unix timestamp when quote expires
    pub expires_at: u64,
    /// Current status
    pub status: QuoteStatus,
    /// Share hash that this quote was created for (from request field)
    pub share_hash_hex: String,
    /// Whether the share found a block
    pub block_found: bool,
    /// Which difficulty tranche this share was issued into
    pub tranche_index: usize,
    /// Keyset the quote's issuance was credited to. Its tokens may only be
    /// minted on this keyset. `None` for quotes created before binding existed.
    pub keyset_id: Option<String>,
}

impl QuoteRecord {
    /// Create a QuoteRecord from a CDK MintQuote.
    fn from_cdk_quote(quote: &MintQuote) -> Self {
        // Extract share hash from request field (format: "ehash:share:<hash>")
        let share_hash_hex = quote
            .request
            .strip_prefix("ehash:share:")
            .unwrap_or("")
            .to_string();

        // Determine status from CDK quote state
        let status = match quote.state() {
            MintQuoteState::Issued => QuoteStatus::Issued,
            MintQuoteState::Paid => QuoteStatus::Paid,
            MintQuoteState::Unpaid => QuoteStatus::Unpaid,
        };

        // Extract pubkey as hex
        let pubkey_hex = quote
            .pubkey
            .as_ref()
            .map(|pk| pk.to_string())
            .unwrap_or_default();

        // block_found is stored in extra_json when the quote was created from a block-finding share.
        // Defaults to false for quotes created before this field was introduced.
        let block_found = quote
            .extra_json
            .as_ref()
            .and_then(|v| v.get("block_found"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let keyset_id = bound_keyset_id(quote);
        let tranche_index = quote
            .extra_json
            .as_ref()
            .and_then(|v| v.get("tranche_index"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;

        QuoteRecord {
            quote_id: quote.id.to_string(),
            pubkey_hex,
            // Convert Amount<CurrencyUnit> to u64 via Amount<()>
            amount: quote.amount.clone().map(|a| u64::from(cdk::Amount::from(a))).unwrap_or(0),
            created_at: quote.created_time,
            expires_at: quote.expiry,
            status,
            share_hash_hex,
            block_found,
            tranche_index,
            keyset_id,
        }
    }
}

/// The keyset a quote's issuance was credited to, from its `extra_json`.
pub fn bound_keyset_id(quote: &MintQuote) -> Option<String> {
    quote
        .extra_json
        .as_ref()
        .and_then(|v| v.get("keyset_id"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

/// Result of share processing — whether it was queued or accumulated.
#[derive(Debug, Clone)]
pub enum ShareAccepted {
    /// Share queued in epoch accumulator (above floor), will batch-commit.
    Queued { amount: u64, tranche_index: usize },
    /// Share accumulated in sub-floor buffer, waiting for threshold.
    Accumulated,
    /// Sub-floor threshold crossed — synthesized Iron entry queued.
    AccumulatedAndFlushed { amount: u64 },
}

/// Manager for creating and tracking quotes.
///
/// This wraps `EhashCdkMint` to provide:
/// - Share processing with duplicate detection
/// - Epoch batching (30s epochs → single DB transaction per batch)
/// - Sub-floor accumulation (tiny shares aggregate until Iron threshold)
/// - Quote queries for NUT-28 endpoint
/// - Statistics tracking
pub struct QuoteManager {
    /// The underlying CDK mint (initialized lazily)
    cdk_mint: RwLock<Option<Arc<EhashCdkMint>>>,
    /// Mint configuration
    config: MintConfig,
    /// Difficulty tranche configuration
    tranches: Vec<TrancheConfig>,
    /// Set of seen share hashes for duplicate detection (hash -> timestamp)
    seen_shares: Arc<RwLock<HashMap<String, u64>>>,
    /// Statistics counters
    stats: Arc<RwLock<QuoteManagerStats>>,
    /// Epoch accumulator: batches above-floor shares per-miner
    epoch_accumulator: Arc<RwLock<ShareEpochAccumulator>>,
    /// Sub-floor accumulator: aggregates tiny shares until Iron threshold
    subfloor_accumulator: Arc<RwLock<SubFloorAccumulator>>,
    /// Epoch duration for dedup TTL calculation
    epoch_duration_secs: u64,
    /// Lifecycle manager that issuance is credited to (set after construction).
    keyset_manager: RwLock<Option<Arc<KeysetLifecycleManager>>>,
}

impl QuoteManager {
    /// Create a new quote manager with epoch batching.
    ///
    /// The CDK mint must be initialized separately via `set_cdk_mint()`.
    pub fn new(config: MintConfig, tranches: Vec<TrancheConfig>) -> Self {
        Self::with_epoch_config(config, tranches, 30, 3600)
    }

    /// Create a new quote manager with custom epoch timing.
    pub fn with_epoch_config(
        config: MintConfig,
        tranches: Vec<TrancheConfig>,
        epoch_duration_secs: u64,
        _subfloor_ttl_secs: u64,
    ) -> Self {
        let iron_floor = tranches.first().map(|t| t.floor).unwrap_or(1e-10);
        let iron_ceiling = tranches.first().map(|t| t.ceiling).unwrap_or(1e-7);
        let iron_base_reward = tranches.first().map(|t| t.base_reward).unwrap_or(100);

        Self {
            cdk_mint: RwLock::new(None),
            config,
            tranches,
            seen_shares: Arc::new(RwLock::new(HashMap::new())),
            stats: Arc::new(RwLock::new(QuoteManagerStats::default())),
            epoch_accumulator: Arc::new(RwLock::new(ShareEpochAccumulator::new(
                Duration::from_secs(epoch_duration_secs),
            ))),
            subfloor_accumulator: Arc::new(RwLock::new(SubFloorAccumulator::new(
                iron_floor,
                iron_ceiling,
                iron_base_reward,
            ))),
            epoch_duration_secs,
            keyset_manager: RwLock::new(None),
        }
    }

    /// Set the lifecycle manager that share issuance is credited to.
    ///
    /// Once set, every accepted share is credited to its tranche's Active
    /// keyset as it arrives, and its quote is bound to that keyset.
    pub async fn set_keyset_manager(&self, manager: Arc<KeysetLifecycleManager>) {
        *self.keyset_manager.write().await = Some(manager);
    }

    /// Credit `amount` to the tranche's Active keyset and return that keyset,
    /// which the resulting quote is bound to. `None` without a lifecycle manager.
    ///
    /// Failing to credit fails the share: issuing tokens that no keyset's
    /// issuance accounts for would let them claim sats backing other tokens.
    async fn credit_issuance(&self, tranche_index: usize, amount: u64) -> Result<Option<String>> {
        let Some(manager) = self.keyset_manager.read().await.clone() else {
            return Ok(None);
        };
        let (keyset_id, _total) = manager
            .record_issued_for_tranche(tranche_index, amount)
            .await
            .map_err(|e| {
                Error::QuoteCreation(format!(
                    "failed to credit {amount} ehash to tranche {tranche_index}: {e}"
                ))
            })?;
        Ok(Some(keyset_id))
    }

    /// Set the CDK mint instance.
    ///
    /// This must be called after creating the QuoteManager but before
    /// processing any shares.
    pub async fn set_cdk_mint(&self, cdk_mint: Arc<EhashCdkMint>) {
        let mut guard = self.cdk_mint.write().await;
        *guard = Some(cdk_mint);
    }

    /// Get the underlying CDK Mint for HTTP API integration.
    pub async fn cdk_mint(&self) -> Option<Arc<Mint>> {
        let guard = self.cdk_mint.read().await;
        guard.as_ref().map(|m| Arc::clone(m.mint()))
    }

    /// Get the epoch accumulator for the drain task.
    pub fn epoch_accumulator(&self) -> Arc<RwLock<ShareEpochAccumulator>> {
        Arc::clone(&self.epoch_accumulator)
    }

    /// Get the sub-floor accumulator for maintenance cleanup.
    pub fn subfloor_accumulator(&self) -> Arc<RwLock<SubFloorAccumulator>> {
        Arc::clone(&self.subfloor_accumulator)
    }

    /// Get a reference to the CDK mint wrapper.
    pub async fn cdk_mint_wrapper(&self) -> Option<Arc<EhashCdkMint>> {
        let guard = self.cdk_mint.read().await;
        guard.as_ref().map(Arc::clone)
    }

    /// Process a share report: classify and route to epoch or sub-floor accumulator.
    ///
    /// Above-floor shares are batched in the epoch accumulator.
    /// Sub-floor shares accumulate until they cross the Iron threshold.
    /// Block-found shares trigger an immediate epoch flush for that miner.
    ///
    /// # Returns
    /// - `Ok(ShareAccepted)` describing how the share was handled
    /// - `Err(Error::DuplicateShare)` if this share was already processed
    pub async fn process_share(&self, report: &ShareReportData) -> Result<ShareAccepted> {
        let share_hash_hex = hex::encode(&report.share_hash);
        let pubkey_hex = hex::encode(&report.pubkey);

        // Fund-safety gate (defense in depth): the difficulty_ratio is decoded
        // verbatim from the wire and shared by both the SV2-TCP and Iroh paths.
        // Non-finite (Infinity/NaN) or non-positive ratios must never reach the
        // issuance accounting below — Infinity saturates the u64 cast, NaN
        // permanently wedges a miner's sub-floor buffer, and both bypass the
        // half-open tranche bands.
        if !report.difficulty_ratio.is_finite() || report.difficulty_ratio <= 0.0 {
            warn!(
                pubkey = %&pubkey_hex[..16.min(pubkey_hex.len())],
                difficulty_ratio = report.difficulty_ratio,
                "Rejected share with non-finite or non-positive difficulty_ratio"
            );
            return Err(Error::InvalidShareData(format!(
                "non-finite or non-positive difficulty_ratio: {}",
                report.difficulty_ratio
            )));
        }

        // Dedup check
        {
            let seen = self.seen_shares.read().await;
            if seen.contains_key(&share_hash_hex) {
                warn!(share_hash = %share_hash_hex, "Duplicate share detected");
                return Err(Error::DuplicateShare(share_hash_hex));
            }
        }

        // Mark share as seen immediately (prevents concurrent duplicates)
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        {
            let mut seen = self.seen_shares.write().await;
            seen.insert(share_hash_hex.clone(), now);
        }

        // Classify: does this share qualify for any tranche?
        let issuance = calculate_ehash_amount(
            report.difficulty_ratio,
            report.block_found,
            &self.tranches,
            &self.config,
        );

        // Check sub-floor: if calculate_ehash_amount returns None, it's below all floors.
        // With the default single-tranche (floor=0.0), everything lands above floor.
        // With multi-tranche configs, shares below the lowest floor go to sub-floor.
        let subfloor_threshold = self
            .subfloor_accumulator
            .read()
            .await
            .iron_floor();

        match issuance {
            Some(issuance) if report.difficulty_ratio >= subfloor_threshold => {
                // ABOVE FLOOR: route to epoch accumulator for batch commit
                let amount = issuance.amount;
                let tranche_index = issuance.tranche_index;
                let keyset_id = self.credit_issuance(tranche_index, amount).await?;

                {
                    let mut epoch = self.epoch_accumulator.write().await;
                    epoch.push(
                        pubkey_hex.clone(),
                        report.pubkey.clone(),
                        EpochEntry {
                            amount,
                            share_hash_hex: share_hash_hex.clone(),
                            block_found: report.block_found,
                            tranche_index,
                            keyset_id,
                        },
                    );
                }

                // Update stats
                {
                    let mut stats = self.stats.write().await;
                    stats.total_quotes += 1;
                    stats.total_amount += amount;
                    stats.tracked_shares += 1;
                    if report.block_found {
                        stats.block_finding_quotes += 1;
                    }
                }

                // If block found, flush this miner immediately (keyset rotation depends on it)
                if report.block_found {
                    self.flush_miner_epoch(&pubkey_hex).await?;
                }

                debug!(
                    pubkey = %&pubkey_hex[..16.min(pubkey_hex.len())],
                    amount,
                    tranche_index,
                    block_found = report.block_found,
                    "Share queued in epoch accumulator"
                );

                Ok(ShareAccepted::Queued { amount, tranche_index })
            }
            _ => {
                // SUB-FLOOR: accumulate until threshold
                let flush = {
                    let mut subfloor = self.subfloor_accumulator.write().await;
                    subfloor.push(
                        pubkey_hex.clone(),
                        report.pubkey.clone(),
                        report.difficulty_ratio,
                        share_hash_hex,
                    )
                };

                // Update stats
                {
                    let mut stats = self.stats.write().await;
                    stats.tracked_shares += 1;
                }

                if let Some(flush) = flush {
                    // Threshold crossed — push synthesized Iron entry into epoch accumulator
                    let amount = flush.total_amount;
                    let keyset_id = self.credit_issuance(0, amount).await?;
                    {
                        let mut epoch = self.epoch_accumulator.write().await;
                        epoch.push(
                            flush.pubkey_hex,
                            flush.pubkey,
                            EpochEntry {
                                amount,
                                share_hash_hex: flush.share_hashes.first().cloned().unwrap_or_default(),
                                block_found: false,
                                tranche_index: 0, // Iron
                                keyset_id,
                            },
                        );
                    }
                    {
                        let mut stats = self.stats.write().await;
                        stats.total_quotes += 1;
                        stats.total_amount += amount;
                    }
                    debug!(
                        pubkey = %&pubkey_hex[..16.min(pubkey_hex.len())],
                        amount,
                        "Sub-floor threshold crossed, synthesized Iron entry"
                    );
                    Ok(ShareAccepted::AccumulatedAndFlushed { amount })
                } else {
                    debug!(
                        pubkey = %&pubkey_hex[..16.min(pubkey_hex.len())],
                        difficulty_ratio = report.difficulty_ratio,
                        "Share accumulated in sub-floor buffer"
                    );
                    Ok(ShareAccepted::Accumulated)
                }
            }
        }
    }

    /// Force-flush a miner's epoch buffer and commit to DB immediately.
    /// Used when block_found requires immediate keyset rotation.
    async fn flush_miner_epoch(&self, pubkey_hex: &str) -> Result<()> {
        let flushes = {
            let mut epoch = self.epoch_accumulator.write().await;
            epoch.flush_miner(pubkey_hex)
        };

        if !flushes.is_empty() {
            let cdk_mint = {
                let guard = self.cdk_mint.read().await;
                guard
                    .as_ref()
                    .ok_or_else(|| Error::QuoteCreation("CDK mint not initialized".to_string()))?
                    .clone()
            };
            let quotes = cdk_mint.batch_create_quotes(flushes).await?;
            let mut stats = self.stats.write().await;
            stats.paid_quotes += quotes.len();
        }

        Ok(())
    }

    /// Get all quotes for a pubkey (hex string) from CDK mint.
    pub async fn get_quotes_for_pubkey(&self, pubkey_hex: &str) -> Vec<QuoteRecord> {
        let cdk_mint = {
            let guard = self.cdk_mint.read().await;
            match guard.as_ref() {
                Some(m) => Arc::clone(m.mint()),
                None => return vec![],
            }
        };

        // Parse the pubkey
        let target_pubkey: Option<CdkPublicKey> = pubkey_hex.parse().ok();

        // Get all quotes from CDK mint
        let localstore = cdk_mint.localstore();
        let quotes = match localstore.get_mint_quotes().await {
            Ok(quotes) => quotes,
            Err(e) => {
                warn!(error = %e, "Failed to get quotes from CDK mint");
                return vec![];
            }
        };

        // Filter by pubkey and convert to QuoteRecord
        quotes
            .into_iter()
            .filter(|q| {
                // Match if pubkey matches or if we couldn't parse target pubkey
                match (&q.pubkey, &target_pubkey) {
                    (Some(qpk), Some(tpk)) => qpk == tpk,
                    _ => false,
                }
            })
            .map(|q| QuoteRecord::from_cdk_quote(&q))
            .collect()
    }

    /// Get all quotes for a pubkey (raw 33 bytes).
    pub async fn get_quotes_by_pubkey(&self, pubkey: &[u8; 33]) -> Vec<QuoteRecord> {
        let pubkey_hex = hex::encode(pubkey);
        self.get_quotes_for_pubkey(&pubkey_hex).await
    }

    /// Get a quote by ID from CDK mint.
    pub async fn get_quote(&self, quote_id: &str) -> Option<QuoteRecord> {
        let cdk_mint = {
            let guard = self.cdk_mint.read().await;
            match guard.as_ref() {
                Some(m) => Arc::clone(m.mint()),
                None => return None,
            }
        };

        let localstore = cdk_mint.localstore();
        
        // Get quote by ID
        let quote_uuid = quote_id.parse().ok()?;
        let quote = localstore.get_mint_quote(&quote_uuid).await.ok()??;
        
        Some(QuoteRecord::from_cdk_quote(&quote))
    }

    /// Clean up old share hashes from duplicate detection set and stale sub-floor buffers.
    pub async fn cleanup_expired(&self) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // Dedup only needs to cover adjacent epochs (epoch_duration * 2).
        // CDK's blind_signature uniqueness handles actual double-mint at redemption.
        let cutoff = now.saturating_sub(self.epoch_duration_secs * 2);
        {
            let mut seen = self.seen_shares.write().await;
            let old_count = seen.len();
            seen.retain(|_, timestamp| *timestamp > cutoff);
            let removed = old_count - seen.len();
            if removed > 0 {
                debug!(count = removed, "Cleaned up old share hashes");

                let mut stats = self.stats.write().await;
                stats.tracked_shares = seen.len();
            }
        }

        // Expire stale sub-floor buffers (miners that went offline)
        {
            let mut subfloor = self.subfloor_accumulator.write().await;
            subfloor.cleanup_stale(Duration::from_secs(3600));
        }
    }

    /// Get statistics about the quote manager.
    pub async fn get_stats(&self) -> QuoteManagerStats {
        self.stats.read().await.clone()
    }
}

/// Statistics about the quote manager.
#[derive(Debug, Clone, Default)]
pub struct QuoteManagerStats {
    /// Total number of quotes created
    pub total_quotes: usize,
    /// Number of quotes in paid status (ready for redemption)
    pub paid_quotes: usize,
    /// Number of redeemed quotes
    pub redeemed_quotes: usize,
    /// Number of expired quotes
    pub expired_quotes: usize,
    /// Total ehash amount across all quotes
    pub total_amount: u64,
    /// Number of quotes from block-finding shares
    pub block_finding_quotes: usize,
    /// Number of share hashes being tracked for duplicate detection
    pub tracked_shares: usize,
}

impl std::fmt::Display for QuoteManagerStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "QuoteManagerStats(total={}, paid={}, redeemed={}, expired={}, amount={}, blocks={}, tracked={})",
            self.total_quotes,
            self.paid_quotes,
            self.redeemed_quotes,
            self.expired_quotes,
            self.total_amount,
            self.block_finding_quotes,
            self.tracked_shares,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> MintConfig {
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

    fn test_share_report() -> ShareReportData {
        ShareReportData {
            pubkey: vec![0x02; 33],
            share_hash: vec![0xab; 32],
            difficulty_ratio: 5e-8,
            block_found: false,
        }
    }

    #[test]
    fn test_quote_status_display() {
        assert_eq!(QuoteStatus::Paid.to_string(), "PAID");
        assert_eq!(QuoteStatus::Issued.to_string(), "ISSUED");
        assert_eq!(QuoteStatus::Unpaid.to_string(), "UNPAID");
    }

    #[tokio::test]
    async fn test_share_queued_without_cdk() {
        let config = test_config();
        let manager = QuoteManager::new(config, crate::config::default_tranches());
        let report = test_share_report();

        // Without CDK mint set, shares still get queued in the epoch accumulator
        let result = manager.process_share(&report).await;
        assert!(
            matches!(result, Ok(ShareAccepted::Queued { .. })),
            "Share should be queued even without CDK: {:?}",
            result
        );

        // Verify it landed in the epoch accumulator
        let epoch = manager.epoch_accumulator.read().await;
        assert_eq!(epoch.buffer_count(), 1);
    }

    #[tokio::test]
    async fn test_stats_default() {
        let config = test_config();
        let manager = QuoteManager::new(config, crate::config::default_tranches());

        let stats = manager.get_stats().await;
        assert_eq!(stats.total_quotes, 0);
        assert_eq!(stats.paid_quotes, 0);
        assert_eq!(stats.total_amount, 0);
    }

    #[tokio::test]
    async fn test_cleanup_expired() {
        let config = test_config();
        let manager = QuoteManager::new(config, crate::config::default_tranches());

        // Add a share hash
        {
            let mut seen = manager.seen_shares.write().await;
            seen.insert("test_hash".to_string(), 0); // Very old timestamp
        }

        // Cleanup should remove it
        manager.cleanup_expired().await;

        let seen = manager.seen_shares.read().await;
        assert!(seen.is_empty());
    }

    #[tokio::test]
    async fn test_get_quotes_without_cdk() {
        let config = test_config();
        let manager = QuoteManager::new(config, crate::config::default_tranches());

        // Without CDK mint, should return empty
        let quotes = manager.get_quotes_for_pubkey("deadbeef").await;
        assert!(quotes.is_empty());
    }

    /// Verify that submitting the same share twice is rejected with DuplicateShare.
    #[tokio::test]
    async fn test_duplicate_share_rejection() {
        let config = test_config();
        let manager = QuoteManager::new(config, crate::config::default_tranches());

        let report = test_share_report();

        // First submission — queued
        let first = manager.process_share(&report).await;
        assert!(first.is_ok(), "First submission should succeed, got: {:?}", first);

        // Second submission of the identical share — must be rejected
        let second = manager.process_share(&report).await;
        match second {
            Err(Error::DuplicateShare(hash)) => {
                assert_eq!(
                    hash,
                    hex::encode(&report.share_hash),
                    "DuplicateShare error should carry the correct share hash"
                );
            }
            other => panic!("Expected DuplicateShare error, got: {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_epoch_batching_multiple_shares() {
        let config = test_config();
        let manager = QuoteManager::new(config, crate::config::default_tranches());

        // Submit 5 different shares from same miner
        // ratio 5e-8 is in Iron [1e-10, 1e-7):
        // normalized = (5e-8 - 1e-10) / (1e-7 - 1e-10) ≈ 0.5, amount = 0.5 * 100 = 50
        for i in 0..5 {
            let report = ShareReportData {
                pubkey: vec![0x02; 33],
                share_hash: vec![i; 32],
                difficulty_ratio: 5e-8,
                block_found: false,
            };
            let result = manager.process_share(&report).await;
            assert!(matches!(result, Ok(ShareAccepted::Queued { .. })));
        }

        // All should be in a single miner's epoch buffer
        let epoch = manager.epoch_accumulator.read().await;
        assert_eq!(epoch.buffer_count(), 1);

        // Stats reflect all shares (~50 ehash each)
        let stats = manager.get_stats().await;
        assert_eq!(stats.total_quotes, 5);
        assert_eq!(stats.total_amount, 250);
    }

    #[tokio::test]
    async fn test_subfloor_accumulation() {
        let config = test_config();
        // Iron band: [1e-10, 1e-7), base_reward=100
        let tranches = vec![
            crate::config::TrancheConfig {
                floor: 1e-10,
                ceiling: 1e-7,
                base_reward: 100,
                weight: 1,
            },
        ];
        let manager = QuoteManager::with_epoch_config(config, tranches, 30, 3600);

        // Share below floor (3e-11 < 1e-10) → accumulated
        let report = ShareReportData {
            pubkey: vec![0x02; 33],
            share_hash: vec![0x01; 32],
            difficulty_ratio: 3e-11,
            block_found: false,
        };
        let result = manager.process_share(&report).await;
        assert!(matches!(result, Ok(ShareAccepted::Accumulated)));

        // More sub-floor shares — still accumulating (3e-11 * 3 = 9e-11 < 1e-10)
        for i in 2..4 {
            let report = ShareReportData {
                pubkey: vec![0x02; 33],
                share_hash: vec![i; 32],
                difficulty_ratio: 3e-11,
                block_found: false,
            };
            let result = manager.process_share(&report).await;
            assert!(matches!(result, Ok(ShareAccepted::Accumulated)));
        }

        // 4th share crosses threshold (3e-11 * 4 = 1.2e-10 > iron_floor)
        let report = ShareReportData {
            pubkey: vec![0x02; 33],
            share_hash: vec![0x04; 32],
            difficulty_ratio: 3e-11,
            block_found: false,
        };
        let result = manager.process_share(&report).await;
        assert!(
            matches!(result, Ok(ShareAccepted::AccumulatedAndFlushed { .. })),
            "Expected AccumulatedAndFlushed, got: {:?}",
            result
        );
    }

    #[tokio::test]
    async fn test_luck_passthrough() {
        let config = test_config();
        // Multi-tranche: Iron [1e-10, 1e-7) and Bronze [1e-7, 1e-4)
        let tranches = vec![
            crate::config::TrancheConfig {
                floor: 1e-10,
                ceiling: 1e-7,
                base_reward: 100,
                weight: 1,
            },
            crate::config::TrancheConfig {
                floor: 1e-7,
                ceiling: 1e-4,
                base_reward: 50,
                weight: 10,
            },
        ];
        let manager = QuoteManager::with_epoch_config(config, tranches, 30, 3600);

        // Sub-floor share (below 1e-10)
        let report_sub = ShareReportData {
            pubkey: vec![0x02; 33],
            share_hash: vec![0x01; 32],
            difficulty_ratio: 1e-12,
            block_found: false,
        };
        let result = manager.process_share(&report_sub).await;
        assert!(matches!(result, Ok(ShareAccepted::Accumulated)));

        // Lucky share from same miner — lands in Bronze tier (5e-5 >= 1e-7)
        let report_lucky = ShareReportData {
            pubkey: vec![0x02; 33],
            share_hash: vec![0x02; 32],
            difficulty_ratio: 5e-5,
            block_found: false,
        };
        let result = manager.process_share(&report_lucky).await;
        match result {
            Ok(ShareAccepted::Queued { tranche_index, .. }) => {
                assert_eq!(tranche_index, 1, "Lucky share should land in Bronze (tranche 1)");
            }
            other => panic!("Expected Queued in Bronze tier, got: {:?}", other),
        }

        // Sub-floor accumulator still has the earlier sub-floor share
        let subfloor = manager.subfloor_accumulator.read().await;
        assert_eq!(subfloor.buffer_count(), 1);
    }

    #[tokio::test]
    async fn test_block_found_immediate_flush() {
        use crate::mint::cdk_mint::EhashCdkMint;

        let config = test_config();
        let dir = std::env::temp_dir().join(format!(
            "ehash-mint-block-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("test.db");
        let seed = [42u8; 32];

        let cdk_mint = match EhashCdkMint::new(config.clone(), db_path, seed).await {
            Ok(m) => std::sync::Arc::new(m),
            Err(e) => {
                eprintln!("Skipping test (CDK init failed): {}", e);
                return;
            }
        };

        let manager = QuoteManager::new(config, crate::config::default_tranches());
        manager.set_cdk_mint(cdk_mint).await;

        // Queue a normal share first
        let report = ShareReportData {
            pubkey: vec![0x02; 33],
            share_hash: vec![0x01; 32],
            difficulty_ratio: 0.001,
            block_found: false,
        };
        manager.process_share(&report).await.unwrap();

        // Now a block-found share from same miner triggers immediate flush
        let block_report = ShareReportData {
            pubkey: vec![0x02; 33],
            share_hash: vec![0x02; 32],
            difficulty_ratio: 0.5,
            block_found: true,
        };
        let result = manager.process_share(&block_report).await;
        assert!(
            matches!(result, Ok(ShareAccepted::Queued { .. })),
            "Block found share should be queued and flushed: {:?}",
            result
        );

        // Epoch buffer should be empty (flushed immediately)
        let epoch = manager.epoch_accumulator.read().await;
        assert_eq!(epoch.buffer_count(), 0, "Buffer should be empty after block_found flush");
    }

    /// Every quote records the keyset its issuance was credited to, and that
    /// keyset's tranche, on both the epoch-batch and the sub-floor paths.
    #[tokio::test]
    async fn test_quotes_bound_to_credited_keyset() {
        use crate::keyset::{KeysetLifecycleConfig, KeysetStore, RotateCallback};
        use crate::mint::cdk_mint::EhashCdkMint;
        use std::sync::atomic::{AtomicU64, Ordering};

        let config = test_config();
        let dir = std::env::temp_dir().join(format!(
            "ehash-mint-bind-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let cdk_mint = Arc::new(
            EhashCdkMint::new(config.clone(), dir.join("test.db"), [7u8; 32])
                .await
                .unwrap(),
        );

        // Iron [1e-10, 1e-7) and Bronze [1e-7, 1e-4)
        let tranches = vec![
            TrancheConfig {
                floor: 1e-10,
                ceiling: 1e-7,
                base_reward: 100,
                weight: 1,
            },
            TrancheConfig {
                floor: 1e-7,
                ceiling: 1e-4,
                base_reward: 50,
                weight: 10,
            },
        ];
        let keysets = Arc::new(KeysetLifecycleManager::new(
            KeysetLifecycleConfig::default(),
            Arc::new(KeysetStore::new_in_memory()),
            tranches.clone(),
        ));
        let counter = Arc::new(AtomicU64::new(1));
        let rotate_cb: RotateCallback = Box::new(move || {
            let counter = Arc::clone(&counter);
            Box::pin(async move { Ok(format!("ks_{}", counter.fetch_add(1, Ordering::SeqCst))) })
        });
        keysets.set_rotate_callback(rotate_cb).await;
        keysets
            .initialize_active_keysets("ks_0".to_string())
            .await
            .unwrap();
        let iron_id = keysets
            .store()
            .get_active_for_tranche(0)
            .await
            .unwrap()
            .keyset_id;
        let bronze_id = keysets
            .store()
            .get_active_for_tranche(1)
            .await
            .unwrap()
            .keyset_id;
        assert_ne!(iron_id, bronze_id);

        let manager = QuoteManager::with_epoch_config(config, tranches, 30, 3600);
        manager.set_cdk_mint(cdk_mint).await;
        manager.set_keyset_manager(Arc::clone(&keysets)).await;

        // The generator point: a valid compressed pubkey.
        let pubkey =
            hex::decode("0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798")
                .unwrap();

        // Sub-floor shares cross the Iron floor and synthesize an Iron entry.
        let mut iron_amount = 0;
        for i in 1..=4u8 {
            let report = ShareReportData {
                pubkey: pubkey.clone(),
                share_hash: vec![i; 32],
                difficulty_ratio: 3e-11,
                block_found: false,
            };
            if let ShareAccepted::AccumulatedAndFlushed { amount } =
                manager.process_share(&report).await.unwrap()
            {
                iron_amount = amount;
            }
        }
        assert!(iron_amount > 0, "sub-floor shares should have flushed");

        // A block-found Bronze share flushes both of the miner's buffers.
        let report = ShareReportData {
            pubkey: pubkey.clone(),
            share_hash: vec![0xbb; 32],
            difficulty_ratio: 5e-5,
            block_found: true,
        };
        let bronze_amount = match manager.process_share(&report).await.unwrap() {
            ShareAccepted::Queued {
                amount,
                tranche_index: 1,
            } => amount,
            other => panic!("expected a Bronze share, got {other:?}"),
        };

        let quotes = manager.get_quotes_for_pubkey(&hex::encode(&pubkey)).await;
        assert_eq!(quotes.len(), 2, "one quote per bound keyset: {quotes:?}");
        let iron = quotes.iter().find(|q| q.amount == iron_amount).unwrap();
        assert_eq!(iron.keyset_id.as_deref(), Some(iron_id.as_str()));
        assert_eq!(iron.tranche_index, 0);
        let bronze = quotes.iter().find(|q| q.amount == bronze_amount).unwrap();
        assert_eq!(bronze.keyset_id.as_deref(), Some(bronze_id.as_str()));
        assert_eq!(bronze.tranche_index, 1);
        assert!(bronze.block_found);

        // Issuance was credited to exactly the keysets the quotes are bound to.
        let issued = |id: String| {
            let keysets = Arc::clone(&keysets);
            async move { keysets.store().get(&id).await.unwrap().total_issued_ehash }
        };
        assert_eq!(issued(iron_id).await, iron_amount);
        assert_eq!(issued(bronze_id).await, bronze_amount);

        let _ = std::fs::remove_dir_all(dir);
    }
}
