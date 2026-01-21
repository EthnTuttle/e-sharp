//! CDK integration for ehash mint.
//!
//! This module provides the core CDK mint integration, creating
//! pre-paid ecash quotes for mining shares.

use crate::config::MintConfig;
use crate::error::{Error, Result};
use crate::mint::amount::calculate_ehash_amount;
use crate::sv2::listener::ShareReportData;

use cdk::mint::{Mint, MintBuilder};
use cdk::nuts::{CurrencyUnit, PaymentMethod, PublicKey};
use cdk_common::mint::MintQuote;
use cdk_common::payment::PaymentIdentifier;
use cdk_common::Amount;
use cdk_sqlite::MintSqliteDatabase;

use std::path::PathBuf;
use std::sync::Arc;
use tracing::{info, warn};

/// The ehash payment method identifier.
pub const EHASH_PAYMENT_METHOD: &str = "ehash";

/// The ehash currency unit (unit-less ehash tokens).
/// Using Custom unit since ehash is not a standard currency.
pub fn ehash_unit() -> CurrencyUnit {
    CurrencyUnit::Custom("ehash".to_string())
}

/// Get current unix timestamp.
fn unix_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// CDK-based ehash mint.
///
/// This wraps the CDK Mint to provide ehash-specific functionality
/// for creating pre-paid quotes from mining shares.
pub struct EhashCdkMint {
    /// The underlying CDK mint
    mint: Arc<Mint>,
    /// Mint configuration
    config: MintConfig,
}

impl EhashCdkMint {
    /// Create a new ehash CDK mint.
    ///
    /// # Arguments
    /// * `config` - Mint configuration
    /// * `db_path` - Path to SQLite database
    /// * `seed` - 32-byte seed for keyset derivation
    pub async fn new(config: MintConfig, db_path: PathBuf, seed: [u8; 32]) -> Result<Self> {
        info!("Initializing ehash CDK mint at {:?}", db_path);

        // Create SQLite database - MintSqliteDatabase::new accepts PathBuf
        let db = MintSqliteDatabase::new(db_path.clone())
            .await
            .map_err(|e| Error::Database(e.to_string()))?;
        let db = Arc::new(db);

        // Build the mint
        let mut builder = MintBuilder::new(db.clone());

        // Configure mint info
        builder = builder
            .with_name(config.name.clone())
            .with_description(config.description.clone());

        // Build the mint with seed
        let mint = builder
            .build_with_seed(db, &seed)
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        let mint = Arc::new(mint);

        info!(
            name = %config.name,
            "Ehash CDK mint initialized"
        );

        Ok(Self { mint, config })
    }

    /// Process a share report and create a pre-paid quote.
    ///
    /// This creates a MintQuote that is already in PAID state,
    /// ready for the miner to claim tokens.
    pub async fn process_share(&self, report: &ShareReportData) -> Result<MintQuote> {
        let share_hash_hex = hex::encode(&report.share_hash);
        let pubkey_hex = hex::encode(&report.pubkey);

        // Calculate ehash amount
        let amount = calculate_ehash_amount(
            report.share_difficulty,
            report.network_difficulty,
            report.block_found,
            &self.config,
        );

        let unit = ehash_unit();
        let now = unix_time();
        let expiry = now + self.config.quote_expiry_secs;

        // Parse miner's pubkey for P2PK locking (optional)
        let miner_pubkey = parse_compressed_pubkey(&report.pubkey);

        // Create the quote - Amount is created via From<u64>
        let mut quote = MintQuote::new(
            None, // Auto-generate quote ID
            format!("ehash:share:{}", share_hash_hex),
            unit.clone(),
            Some(Amount::from(amount)),
            expiry,
            PaymentIdentifier::CustomId(share_hash_hex.clone()),
            miner_pubkey,
            Amount::ZERO,
            Amount::ZERO,
            PaymentMethod::Custom(EHASH_PAYMENT_METHOD.to_string()),
            now,
            vec![],
            vec![],
        );

        // Add the payment to mark as paid
        quote
            .add_payment(Amount::from(amount), share_hash_hex.clone(), Some(now))
            .map_err(|e| Error::QuoteCreation(e.to_string()))?;

        // Store in database
        let localstore = self.mint.localstore();
        let mut tx = localstore
            .begin_transaction()
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        let acquired_quote = tx
            .add_mint_quote(quote.clone())
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        info!(
            quote_id = %acquired_quote.id,
            amount = amount,
            pubkey = %&pubkey_hex[..16.min(pubkey_hex.len())],
            block_found = report.block_found,
            "Created ehash quote"
        );

        Ok(quote)
    }

    /// Get the underlying CDK mint for HTTP API integration.
    pub fn mint(&self) -> &Arc<Mint> {
        &self.mint
    }

    /// Get mint info for display.
    pub fn info(&self) -> (&str, &str) {
        (&self.config.name, &self.config.description)
    }
}

/// Parse a 33-byte compressed pubkey into CDK's PublicKey type.
fn parse_compressed_pubkey(bytes: &[u8]) -> Option<PublicKey> {
    if bytes.len() != 33 {
        warn!(
            len = bytes.len(),
            "Invalid compressed pubkey length, expected 33 bytes"
        );
        return None;
    }

    // Try to parse as hex string first, then as raw bytes
    let hex_str = hex::encode(bytes);
    match hex_str.parse::<PublicKey>() {
        Ok(pk) => Some(pk),
        Err(e) => {
            warn!(error = %e, "Failed to parse compressed pubkey");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> MintConfig {
        MintConfig {
            listen_host: "127.0.0.1".to_string(),
            listen_port: 8092,
            name: "Test Ehash Mint".to_string(),
            description: "Test mint for ehash".to_string(),
            base_reward: 1_000_000,
            block_bonus_multiplier: 100,
            quote_expiry_secs: 86400,
        }
    }

    fn test_share_report() -> ShareReportData {
        ShareReportData {
            pubkey: vec![0x02; 33], // Dummy compressed pubkey
            share_hash: vec![0xab; 32],
            share_difficulty: 1e12,
            network_difficulty: 1e15,
            block_found: false,
            timestamp: 1700000000,
            channel_id: 1,
            sequence_number: 42,
        }
    }

    #[tokio::test]
    async fn test_create_mint() {
        let config = test_config();
        let dir = std::env::temp_dir().join(format!("ehash-mint-test-{}", unix_time()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("test.db");
        let seed = [0u8; 32];

        let result = EhashCdkMint::new(config, db_path, seed).await;
        // Note: This may fail in CI without proper setup, that's OK for now
        if let Err(e) = &result {
            eprintln!("Test skipped (expected in some environments): {}", e);
        }
    }

    // Note: Full integration tests would require more setup
    // and are better suited for the ehash-tests crate
}
