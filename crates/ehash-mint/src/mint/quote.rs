//! Quote management for ehash ecash tokens.
//!
//! This module provides stubbed quote management functionality.
//! Full CDK integration will be added later.

use crate::config::MintConfig;
use crate::error::{Error, Result};
use crate::mint::amount::calculate_ehash_amount;
use crate::sv2::listener::ShareReportData;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

/// Status of a quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteStatus {
    /// Quote created and paid (ready for redemption)
    Paid,
    /// Quote has been redeemed
    Redeemed,
    /// Quote has expired
    Expired,
}

/// A record of a created quote.
#[derive(Debug, Clone)]
pub struct QuoteRecord {
    /// Unique quote ID (derived from share hash)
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
    /// Share hash that this quote was created for
    pub share_hash_hex: String,
    /// Whether the share found a block
    pub block_found: bool,
}

/// Manager for creating and tracking quotes.
///
/// This is a stub implementation that stores quotes in memory.
/// Full CDK integration will replace this with proper ecash minting.
pub struct QuoteManager {
    /// Mint configuration
    config: MintConfig,
    /// In-memory quote storage (to be replaced with CDK)
    quotes: Arc<RwLock<HashMap<String, QuoteRecord>>>,
    /// Set of seen share hashes for duplicate detection
    seen_shares: Arc<RwLock<HashMap<String, u64>>>,
}

impl QuoteManager {
    /// Create a new quote manager.
    pub fn new(config: MintConfig) -> Self {
        Self {
            config,
            quotes: Arc::new(RwLock::new(HashMap::new())),
            seen_shares: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Process a share report and create a quote.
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

        // Calculate ehash amount from difficulty ratio
        let amount = calculate_ehash_amount(
            report.difficulty_ratio,
            report.block_found,
            &self.config,
        );

        // Generate quote ID from share hash
        let quote_id = format!("ehash_{}", &share_hash_hex[..16]);

        // Get timestamps
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let expires_at = now + self.config.quote_expiry_secs;

        // Create quote record
        let pubkey_hex = hex::encode(&report.pubkey);
        let record = QuoteRecord {
            quote_id: quote_id.clone(),
            pubkey_hex: pubkey_hex.clone(),
            amount,
            created_at: now,
            expires_at,
            status: QuoteStatus::Paid,
            share_hash_hex: share_hash_hex.clone(),
            block_found: report.block_found,
        };

        // Store quote and mark share as seen
        {
            let mut quotes = self.quotes.write().await;
            let mut seen = self.seen_shares.write().await;

            quotes.insert(quote_id.clone(), record.clone());
            seen.insert(share_hash_hex.clone(), now);
        }

        info!(
            quote_id = %quote_id,
            amount = amount,
            pubkey = %&pubkey_hex[..16],
            difficulty_ratio = report.difficulty_ratio,
            block_found = report.block_found,
            "Created ehash quote"
        );

        Ok(record)
    }

    /// Get a quote by ID.
    pub async fn get_quote(&self, quote_id: &str) -> Option<QuoteRecord> {
        let quotes = self.quotes.read().await;
        quotes.get(quote_id).cloned()
    }

    /// Get all quotes for a pubkey.
    pub async fn get_quotes_for_pubkey(&self, pubkey_hex: &str) -> Vec<QuoteRecord> {
        let quotes = self.quotes.read().await;
        quotes
            .values()
            .filter(|q| q.pubkey_hex == pubkey_hex)
            .cloned()
            .collect()
    }

    /// Mark a quote as redeemed.
    pub async fn mark_redeemed(&self, quote_id: &str) -> Result<()> {
        let mut quotes = self.quotes.write().await;
        if let Some(quote) = quotes.get_mut(quote_id) {
            quote.status = QuoteStatus::Redeemed;
            debug!(quote_id = %quote_id, "Quote marked as redeemed");
            Ok(())
        } else {
            Err(Error::QuoteCreation(format!(
                "Quote not found: {}",
                quote_id
            )))
        }
    }

    /// Clean up expired quotes and old share hashes.
    pub async fn cleanup_expired(&self) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // Clean up expired quotes
        {
            let mut quotes = self.quotes.write().await;
            let expired: Vec<String> = quotes
                .iter()
                .filter(|(_, q)| q.expires_at < now && q.status == QuoteStatus::Paid)
                .map(|(k, _)| k.clone())
                .collect();

            for quote_id in &expired {
                if let Some(q) = quotes.get_mut(quote_id) {
                    q.status = QuoteStatus::Expired;
                }
            }

            if !expired.is_empty() {
                debug!(count = expired.len(), "Marked quotes as expired");
            }
        }

        // Clean up old share hashes (keep for 2x quote expiry time)
        let cutoff = now.saturating_sub(self.config.quote_expiry_secs * 2);
        {
            let mut seen = self.seen_shares.write().await;
            let old_count = seen.len();
            seen.retain(|_, timestamp| *timestamp > cutoff);
            let removed = old_count - seen.len();
            if removed > 0 {
                debug!(count = removed, "Cleaned up old share hashes");
            }
        }
    }

    /// Get statistics about the quote manager.
    pub async fn get_stats(&self) -> QuoteManagerStats {
        let quotes = self.quotes.read().await;
        let seen = self.seen_shares.read().await;

        let total_quotes = quotes.len();
        let paid_quotes = quotes.values().filter(|q| q.status == QuoteStatus::Paid).count();
        let redeemed_quotes = quotes
            .values()
            .filter(|q| q.status == QuoteStatus::Redeemed)
            .count();
        let expired_quotes = quotes
            .values()
            .filter(|q| q.status == QuoteStatus::Expired)
            .count();
        let total_amount: u64 = quotes.values().map(|q| q.amount).sum();
        let block_finding_quotes = quotes.values().filter(|q| q.block_found).count();

        QuoteManagerStats {
            total_quotes,
            paid_quotes,
            redeemed_quotes,
            expired_quotes,
            total_amount,
            block_finding_quotes,
            tracked_shares: seen.len(),
        }
    }
}

/// Statistics about the quote manager.
#[derive(Debug, Clone)]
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

    #[tokio::test]
    async fn test_process_share() {
        let config = test_config();
        let manager = QuoteManager::new(config);
        let report = test_share_report();

        let record = manager.process_share(&report).await.unwrap();

        assert_eq!(record.amount, 1000); // 0.001 * 1_000_000
        assert_eq!(record.status, QuoteStatus::Paid);
        assert!(!record.block_found);
    }

    #[tokio::test]
    async fn test_duplicate_share_rejected() {
        let config = test_config();
        let manager = QuoteManager::new(config);
        let report = test_share_report();

        // First submission succeeds
        manager.process_share(&report).await.unwrap();

        // Second submission fails
        let result = manager.process_share(&report).await;
        assert!(matches!(result, Err(Error::DuplicateShare(_))));
    }

    #[tokio::test]
    async fn test_get_quote() {
        let config = test_config();
        let manager = QuoteManager::new(config);
        let report = test_share_report();

        let record = manager.process_share(&report).await.unwrap();
        let retrieved = manager.get_quote(&record.quote_id).await;

        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().quote_id, record.quote_id);
    }

    #[tokio::test]
    async fn test_mark_redeemed() {
        let config = test_config();
        let manager = QuoteManager::new(config);
        let report = test_share_report();

        let record = manager.process_share(&report).await.unwrap();
        manager.mark_redeemed(&record.quote_id).await.unwrap();

        let retrieved = manager.get_quote(&record.quote_id).await.unwrap();
        assert_eq!(retrieved.status, QuoteStatus::Redeemed);
    }

    #[tokio::test]
    async fn test_stats() {
        let config = test_config();
        let manager = QuoteManager::new(config);
        let report = test_share_report();

        manager.process_share(&report).await.unwrap();

        let stats = manager.get_stats().await;
        assert_eq!(stats.total_quotes, 1);
        assert_eq!(stats.paid_quotes, 1);
        assert_eq!(stats.total_amount, 1000);
        assert_eq!(stats.tracked_shares, 1);
    }

    #[tokio::test]
    async fn test_block_found_bonus() {
        let config = test_config();
        let manager = QuoteManager::new(config);
        let mut report = test_share_report();
        report.block_found = true;
        report.share_hash = vec![0xcd; 32]; // Different hash to avoid duplicate

        let record = manager.process_share(&report).await.unwrap();

        // 0.001 * 1_000_000 * 100 (bonus) = 100_000
        assert_eq!(record.amount, 100_000);
        assert!(record.block_found);
    }
}
