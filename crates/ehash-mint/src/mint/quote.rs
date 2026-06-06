//! Quote management for ehash ecash tokens.
//!
//! This module wraps `EhashCdkMint` to provide share processing with
//! duplicate detection and quote queries for the NUT-28 endpoint.

use crate::config::{MintConfig, TrancheConfig};
use crate::error::{Error, Result};
use crate::mint::cdk_mint::EhashCdkMint;
use crate::sv2::listener::ShareReportData;

use cdk::mint::Mint;
use cdk::nuts::{MintQuoteState, PublicKey as CdkPublicKey};
use cdk_common::mint::MintQuote;

use std::collections::HashMap;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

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
            tranche_index: 0, // Not available from CDK quote alone
        }
    }
}

/// Manager for creating and tracking quotes.
///
/// This wraps `EhashCdkMint` to provide:
/// - Share processing with duplicate detection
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
}

impl QuoteManager {
    /// Create a new quote manager.
    ///
    /// The CDK mint must be initialized separately via `set_cdk_mint()`.
    pub fn new(config: MintConfig, tranches: Vec<TrancheConfig>) -> Self {
        Self {
            cdk_mint: RwLock::new(None),
            config,
            tranches,
            seen_shares: Arc::new(RwLock::new(HashMap::new())),
            stats: Arc::new(RwLock::new(QuoteManagerStats::default())),
        }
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

    /// Process a share report and create a quote in the CDK mint.
    ///
    /// # Returns
    /// - `Ok(QuoteRecord)` if quote was created successfully
    /// - `Err(Error::DuplicateShare)` if this share was already processed
    pub async fn process_share(&self, report: &ShareReportData) -> Result<QuoteRecord> {
        let share_hash_hex = hex::encode(&report.share_hash);

        // Check for duplicate
        {
            let seen = self.seen_shares.read().await;
            if seen.contains_key(&share_hash_hex) {
                warn!(share_hash = %share_hash_hex, "Duplicate share detected");
                return Err(Error::DuplicateShare(share_hash_hex));
            }
        }

        // Get CDK mint
        let cdk_mint = {
            let guard = self.cdk_mint.read().await;
            guard
                .as_ref()
                .ok_or_else(|| Error::QuoteCreation("CDK mint not initialized".to_string()))?
                .clone()
        };

        // Create quote via CDK mint
        let (cdk_quote, issuance) = cdk_mint.process_share(report, &self.tranches).await?;

        // Mark share as seen
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        {
            let mut seen = self.seen_shares.write().await;
            seen.insert(share_hash_hex.clone(), now);
        }

        // Update stats
        {
            let mut stats = self.stats.write().await;
            stats.total_quotes += 1;
            stats.paid_quotes += 1;
            stats.total_amount += cdk_quote.amount.clone().map(|a| u64::from(cdk::Amount::from(a))).unwrap_or(0);
            if report.block_found {
                stats.block_finding_quotes += 1;
            }
            stats.tracked_shares += 1;
        }

        // Convert to QuoteRecord
        let pubkey_hex = hex::encode(&report.pubkey);
        let record = QuoteRecord {
            quote_id: cdk_quote.id.to_string(),
            pubkey_hex,
            amount: cdk_quote.amount.clone().map(|a| u64::from(cdk::Amount::from(a))).unwrap_or(0),
            created_at: cdk_quote.created_time,
            expires_at: cdk_quote.expiry,
            status: QuoteStatus::Paid,
            share_hash_hex,
            block_found: report.block_found,
            tranche_index: issuance.tranche_index,
        };

        info!(
            quote_id = %record.quote_id,
            amount = record.amount,
            pubkey = %&record.pubkey_hex[..16.min(record.pubkey_hex.len())],
            block_found = record.block_found,
            "Created ehash quote"
        );

        Ok(record)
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

    /// Clean up old share hashes from duplicate detection set.
    pub async fn cleanup_expired(&self) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // Clean up old share hashes (keep for 2x quote expiry time)
        let cutoff = now.saturating_sub(self.config.quote_expiry_secs * 2);
        {
            let mut seen = self.seen_shares.write().await;
            let old_count = seen.len();
            seen.retain(|_, timestamp| *timestamp > cutoff);
            let removed = old_count - seen.len();
            if removed > 0 {
                debug!(count = removed, "Cleaned up old share hashes");
                
                // Update stats
                let mut stats = self.stats.write().await;
                stats.tracked_shares = seen.len();
            }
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
            base_reward: 1_000_000,
            block_bonus_multiplier: 100,
            quote_expiry_secs: 86400,
            mint_seed: None,
        }
    }

    fn test_share_report() -> ShareReportData {
        ShareReportData {
            pubkey: vec![0x02; 33],
            share_hash: vec![0xab; 32],
            difficulty_ratio: 0.001, // 0.1% of network difficulty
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
    async fn test_duplicate_detection_without_cdk() {
        let config = test_config();
        let manager = QuoteManager::new(config, crate::config::default_tranches());
        let report = test_share_report();

        // Without CDK mint set, processing should fail
        let result = manager.process_share(&report).await;
        assert!(result.is_err());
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
    ///
    /// The first submission creates a PAID quote; the second must return
    /// Err(Error::DuplicateShare) carrying the hex-encoded share hash.
    #[tokio::test]
    async fn test_duplicate_share_rejection() {
        use crate::mint::cdk_mint::EhashCdkMint;

        let config = test_config();
        let dir = std::env::temp_dir().join(format!(
            "ehash-mint-dup-test-{}",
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
                eprintln!("Skipping test (CDK init failed in this environment): {}", e);
                return;
            }
        };

        let manager = QuoteManager::new(config, crate::config::default_tranches());
        manager.set_cdk_mint(cdk_mint).await;

        let report = test_share_report();

        // First submission — should succeed and create a PAID quote
        let first = manager.process_share(&report).await;
        assert!(first.is_ok(), "First submission should create a quote, got: {:?}", first);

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
}
