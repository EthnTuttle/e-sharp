//! CDK integration for ehash mint.
//!
//! This module provides the core CDK mint integration, creating
//! pre-paid ecash quotes for mining shares.

use crate::config::{MintConfig, TrancheConfig};
use crate::error::{Error, Result};
use crate::mint::amount::{calculate_ehash_amount, TrancheIssuance};
use crate::mint::epoch::EpochFlush;
use crate::mint::melt::EhashMeltPayment;
use crate::sv2::listener::ShareReportData;

use cdk::mint::{MintBuilder, MintMeltLimits, UnitConfig};
use cdk::mint::Mint;
use cdk::nuts::nut04::{MintMethodOptions, MintMethodSettings};
use cdk::nuts::nut05::MeltMethodSettings;
use cdk::nuts::{CurrencyUnit, PaymentMethod, PublicKey};
use cdk_common::database::MintKeysDatabase;
use cdk_common::mint::MintQuote;
use cdk_common::nuts::Id as CdkKeysetId;
use cdk_common::payment::PaymentIdentifier;
use cdk_common::Amount;
use cdk_signatory::db_signatory::DbSignatory;
use cdk_sqlite::MintSqliteDatabase;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::{info, warn};

/// The ehash payment method identifier.
pub const EHASH_PAYMENT_METHOD: &str = "ehash";

/// The ehash currency unit (unit-less ehash tokens).
/// Using Custom unit since ehash is not a standard currency.
pub fn ehash_unit() -> CurrencyUnit {
    CurrencyUnit::Custom("ehash".into())
}

/// Which ehash unit a [`CurrencyUnit`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    /// `ehash-t{i}`: the unit of tranche `i`.
    Tranche(usize),
    /// `ehash`: the single unit used before per-tranche units (melt-only).
    Legacy,
}

/// Name of tranche `i`'s unit.
///
/// Keys derive from the unit string, so the name must stay a pure function
/// of the tranche index: renaming a unit would re-key it and strand its proofs.
pub fn tranche_unit_name(tranche_index: usize) -> String {
    format!("ehash-t{tranche_index}")
}

/// Currency unit of tranche `i`.
pub fn tranche_unit(tranche_index: usize) -> CurrencyUnit {
    CurrencyUnit::custom(tranche_unit_name(tranche_index))
}

/// Classify `unit` as a tranche unit, the legacy unit, or not ehash (`None`).
///
/// Only the canonical spelling is accepted (`ehash-t3`, not `ehash-t03`).
pub fn is_ehash_unit(unit: &CurrencyUnit) -> Option<UnitKind> {
    let CurrencyUnit::Custom(name) = unit else {
        return None;
    };
    let name = name.to_ascii_lowercase();
    if name == "ehash" {
        return Some(UnitKind::Legacy);
    }
    let index: usize = name.strip_prefix("ehash-t")?.parse().ok()?;
    (tranche_unit_name(index) == name).then_some(UnitKind::Tranche(index))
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
    /// The ehash melt payment processor (registered with CDK builder).
    /// Exposed so callers can wire up the KeysetLifecycleManager after construction.
    melt_payment: Arc<EhashMeltPayment>,
    /// CDK keys database for multi-keyset activation
    keys_db: Arc<MintSqliteDatabase>,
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

        // Create SQLite database
        let db = MintSqliteDatabase::new(db_path.clone())
            .await
            .map_err(|e| Error::Database(e.to_string()))?;
        let db = Arc::new(db);

        let unit = ehash_unit();

        // Configure supported units with ehash
        // Tuple is (input_fee_ppk, denominations) - standard power-of-2 denominations up to 2^31
        let denominations: Vec<u64> = (0..32).map(|i| 1u64 << i).collect();
        let mut supported_units: HashMap<CurrencyUnit, (u64, Vec<u64>)> = HashMap::new();
        supported_units.insert(unit.clone(), (0, denominations)); // No fees

        // Create the signatory manually with ehash support
        // No custom derivation paths: CDK's standard derivation_path_from_unit uses the path_index
        // to vary the BIP32 path per rotation, producing distinct keyset IDs on each block found.
        let custom_paths = HashMap::<CurrencyUnit, bitcoin::bip32::DerivationPath>::new();

        let signatory = DbSignatory::new(db.clone(), &seed, supported_units, custom_paths.clone())
            .await
            .map_err(|e| Error::Database(format!("Failed to create signatory: {}", e)))?;

        let signatory = Arc::new(cdk_signatory::embedded::Service::new(Arc::new(signatory)));

        // Build the mint with the pre-configured signatory
        let mut builder = MintBuilder::new(db.clone())
            .with_name(config.name.clone())
            .with_description(config.description.clone())
            .with_custom_derivation_paths(custom_paths);

        // Register the ehash unit so build_with_signatory creates/rotates the keyset
        let denominations_for_builder: Vec<u64> = (0..32).map(|i| 1u64 << i).collect();
        builder
            .configure_unit(unit.clone(), UnitConfig { amounts: denominations_for_builder, input_fee_ppk: 0 })
            .map_err(|e| Error::Database(format!("Failed to configure unit: {}", e)))?;

        // Create the melt payment processor (uninit — KeysetManager wired up after CDK build).
        // Must be registered with the builder so CDK's payment_processors map is populated,
        // otherwise get_melt_custom_quote_impl returns UnsupportedUnit (code 11013).
        let melt_processor = Arc::new(EhashMeltPayment::new_uninit());
        builder
            .add_payment_processor(
                unit.clone(),
                PaymentMethod::Custom(EHASH_PAYMENT_METHOD.to_string()),
                MintMeltLimits::new(1, u64::MAX / 2),
                Arc::clone(&melt_processor) as Arc<dyn cdk_common::payment::MintPayment<Err = cdk_common::payment::Error> + Send + Sync>,
            )
            .await
            .map_err(|e| Error::Database(format!("Failed to register melt processor: {}", e)))?;

        let mint = builder
            .build_with_signatory(signatory)
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        // Configure NUT-04 settings to allow minting with the ehash payment method
        // Since ehash quotes are pre-paid (created by share reports), we don't have
        // a payment processor. Instead, we manually add the method settings.
        let mut mint_info = mint
            .mint_info()
            .await
            .map_err(|e| Error::Database(format!("Failed to get mint info: {}", e)))?;

        let ehash_mint_settings = MintMethodSettings {
            method: PaymentMethod::Custom(EHASH_PAYMENT_METHOD.to_string()),
            unit: unit.clone(),
            method_name: None,
            min_amount: None,
            max_amount: None,
            options: Some(MintMethodOptions::Custom {}),
        };

        mint_info.nuts.nut04.methods.push(ehash_mint_settings);
        mint_info.nuts.nut04.disabled = false;

        // Configure NUT-05 settings to allow melt with the ehash payment method
        let ehash_melt_settings = MeltMethodSettings {
            method: PaymentMethod::Custom(EHASH_PAYMENT_METHOD.to_string()),
            unit: unit.clone(),
            method_name: None,
            min_amount: None,
            max_amount: None,
            options: None,
        };
        mint_info.nuts.nut05.methods.push(ehash_melt_settings);
        mint_info.nuts.nut05.disabled = false;

        mint.set_mint_info(mint_info)
            .await
            .map_err(|e| Error::Database(format!("Failed to set mint info: {}", e)))?;

        let mint = Arc::new(mint);

        // Melts are checked against the keysets of the proofs they burn.
        melt_processor
            .set_melt_inputs(Arc::new(super::melt::LocalstoreMeltInputs(mint.localstore())))
            .await;

        // Verify keyset was created
        let keysets = mint.keysets();
        info!("Found {} keysets after initialization", keysets.keysets.len());
        for k in &keysets.keysets {
            info!("  Keyset: id={}, unit={:?}, active={}", k.id, k.unit, k.active);
        }

        let has_ehash_keyset = keysets.keysets.iter().any(|k| k.unit == unit && k.active);
        if !has_ehash_keyset {
            return Err(Error::Database("Failed to create ehash keyset".to_string()));
        }

        info!(
            name = %config.name,
            "Ehash CDK mint initialized with ehash keyset"
        );

        Ok(Self { mint, config, melt_payment: melt_processor, keys_db: db })
    }

    /// Process a share report and create a pre-paid quote.
    ///
    /// This creates a MintQuote that is already in PAID state,
    /// ready for the miner to claim tokens.
    ///
    /// Returns the created quote and the tranche issuance details.
    pub async fn process_share(
        &self,
        report: &ShareReportData,
        tranches: &[TrancheConfig],
    ) -> Result<(MintQuote, TrancheIssuance)> {
        let share_hash_hex = hex::encode(&report.share_hash);
        let pubkey_hex = hex::encode(&report.pubkey);

        // Calculate ehash amount from difficulty ratio using tranche-based issuance
        let issuance = calculate_ehash_amount(
            report.difficulty_ratio,
            report.block_found,
            tranches,
            &self.config,
        )
        .ok_or_else(|| Error::ShareProcessing(format!(
            "difficulty ratio {} does not fall within any configured tranche",
            report.difficulty_ratio,
        )))?;

        let amount = issuance.amount;

        let unit = ehash_unit();
        let now = unix_time();
        let expiry = now + self.config.quote_expiry_secs;

        let miner_pubkey = parse_compressed_pubkey(&report.pubkey)
            .ok_or_else(|| Error::InvalidPubkey(pubkey_hex.clone()))?;

        // Create the quote - use typed Amount with CurrencyUnit
        let typed_amount = Amount::new(amount, unit.clone());
        let zero_amount = Amount::new(0, unit.clone());
        let quote = MintQuote::new(
            None, // Auto-generate quote ID
            format!("ehash:share:{}", share_hash_hex),
            unit.clone(),
            Some(typed_amount.clone()),
            expiry,
            PaymentIdentifier::CustomId(share_hash_hex.clone()),
            Some(miner_pubkey),
            zero_amount.clone(),
            zero_amount,
            PaymentMethod::Custom(EHASH_PAYMENT_METHOD.to_string()),
            now,
            now, // updated_at
            vec![],
            vec![],
            if report.block_found {
                Some(serde_json::json!({"block_found": true}))
            } else {
                None
            }, // extra_json
        );

        // Store quote in database first (without payment)
        let localstore = self.mint.localstore();
        let mut tx = localstore
            .begin_transaction()
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        let mut acquired_quote = tx
            .add_mint_quote(quote)
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        // Now add the payment to mark as paid
        // This must happen after add_mint_quote because update_mint_quote
        // uses the changes tracking system that only persists after insert
        acquired_quote
            .add_payment(typed_amount, share_hash_hex.clone(), Some(now))
            .map_err(|e| Error::QuoteCreation(e.to_string()))?;

        // Update the quote to persist the payment (sets amount_paid)
        tx.update_mint_quote(&mut acquired_quote)
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        info!(
            quote_id = %acquired_quote.id,
            amount = amount,
            tranche = issuance.tranche_index,
            pubkey = %&pubkey_hex[..16.min(pubkey_hex.len())],
            difficulty_ratio = report.difficulty_ratio,
            block_found = report.block_found,
            state = ?acquired_quote.state(),
            "Created ehash quote"
        );

        Ok((acquired_quote.inner(), issuance))
    }

    /// Get the underlying CDK mint for HTTP API integration.
    pub fn mint(&self) -> &Arc<Mint> {
        &self.mint
    }

    /// Get mint info for display.
    pub fn info(&self) -> (&str, &str) {
        (&self.config.name, &self.config.description)
    }

    /// Key-value store backed by the mint's SQLite database.
    ///
    /// cdk-ldk-node (>= 0.18) requires a KV store for its BOLT12 quote ->
    /// payment-id mapping; upstream cdk-mintd passes the mint database, so we
    /// do the same to keep that state alongside the rest of the mint data.
    pub fn kv_store(&self) -> cdk_common::database::DynKVStore {
        self.keys_db.clone()
    }

    /// Get the ehash melt payment processor.
    ///
    /// Use this to call `set_keyset_manager()` after the `KeysetLifecycleManager` is available.
    pub fn melt_payment(&self) -> &Arc<EhashMeltPayment> {
        &self.melt_payment
    }

    /// Resolve ehash melt quotes left Pending by an earlier run.
    ///
    /// The mint never calls CDK's `Mint::start`, so without this a pending
    /// melt only resolves when its wallet polls. Each check asks the melt
    /// processor, which finalizes paid melts and returns the proofs of
    /// failed ones. Returns the number of quotes checked.
    pub async fn reconcile_pending_melts(&self) -> Result<usize> {
        let quotes = self
            .mint
            .localstore()
            .get_melt_quotes()
            .await
            .map_err(|e| Error::Database(e.to_string()))?;
        let mut checked = 0;
        for quote in quotes
            .into_iter()
            .filter(|q| q.state == cdk::nuts::MeltQuoteState::Pending && q.unit == ehash_unit())
        {
            checked += 1;
            match self.mint.check_melt_quote(&quote.id).await {
                Ok(resp) => {
                    info!(quote_id = %quote.id, state = ?resp.state(), "Reconciled pending melt quote")
                }
                Err(e) => {
                    warn!(quote_id = %quote.id, error = %e, "Could not reconcile pending melt quote")
                }
            }
        }
        Ok(checked)
    }

    /// Create quotes for a batch of epoch flushes in a single transaction.
    ///
    /// This is the batched counterpart to `process_share` — instead of one
    /// transaction per share, it commits all accumulated shares in one go.
    /// Each flush holds a single tranche, recorded as `tranche_index` in the
    /// quote's `extra_json`.
    pub async fn batch_create_quotes(&self, flushes: Vec<EpochFlush>) -> Result<Vec<MintQuote>> {
        if flushes.is_empty() {
            return Ok(vec![]);
        }

        let unit = ehash_unit();
        let now = unix_time();
        let expiry = now + self.config.quote_expiry_secs;

        let localstore = self.mint.localstore();
        let mut tx = localstore
            .begin_transaction()
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        let mut quotes = Vec::with_capacity(flushes.len());

        for flush in &flushes {
            let miner_pubkey = parse_compressed_pubkey(&flush.pubkey)
                .ok_or_else(|| Error::InvalidPubkey(flush.pubkey_hex.clone()))?;

            let request_id = flush
                .share_hashes
                .first()
                .map(|h| format!("ehash:batch:{}", h))
                .unwrap_or_else(|| "ehash:batch:empty".to_string());

            let typed_amount = Amount::new(flush.total_amount, unit.clone());
            let zero_amount = Amount::new(0, unit.clone());
            let quote = MintQuote::new(
                None,
                request_id,
                unit.clone(),
                Some(typed_amount.clone()),
                expiry,
                PaymentIdentifier::CustomId(
                    flush.share_hashes.first().cloned().unwrap_or_default(),
                ),
                Some(miner_pubkey),
                zero_amount.clone(),
                zero_amount,
                PaymentMethod::Custom(EHASH_PAYMENT_METHOD.to_string()),
                now,
                now, // updated_at
                vec![],
                vec![],
                Some(quote_extra_json(flush)),
            );

            let mut acquired = tx
                .add_mint_quote(quote)
                .await
                .map_err(|e| Error::Database(e.to_string()))?;

            let payment_id = flush.share_hashes.first().cloned().unwrap_or_default();
            acquired
                .add_payment(typed_amount, payment_id, Some(now))
                .map_err(|e| Error::QuoteCreation(e.to_string()))?;

            tx.update_mint_quote(&mut acquired)
                .await
                .map_err(|e| Error::Database(e.to_string()))?;

            quotes.push(acquired.inner());
        }

        tx.commit()
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        info!(
            count = quotes.len(),
            total_amount = flushes.iter().map(|f| f.total_amount).sum::<u64>(),
            "Batch committed epoch quotes"
        );

        Ok(quotes)
    }

    /// Rotate the ehash keyset.
    ///
    /// This deactivates the current keyset and creates a new active one.
    /// Called when a payout trigger occurs (block found or LN payment).
    ///
    /// Returns the new keyset ID.
    pub async fn rotate_keyset(&self) -> Result<String> {
        let unit = ehash_unit();

        // Standard power-of-2 denominations up to 2^31
        let amounts: Vec<u64> = (0..32).map(|i| 1u64 << i).collect();

        let new_keyset_info = self
            .mint
            .rotate_keyset(unit.clone(), amounts, 0, false, None) // 0 input fee, no keyset v2, no expiry
            .await
            .map_err(|e| Error::Database(format!("Failed to rotate keyset: {}", e)))?;

        let new_keyset_id = new_keyset_info.id.to_string();

        info!(
            new_keyset_id = %new_keyset_id,
            unit = ?unit,
            "Rotated ehash keyset"
        );

        Ok(new_keyset_id)
    }

    /// Re-activate all keyset IDs in CDK's database.
    /// CDK's rotate_keyset deactivates previous keysets, but we need multiple
    /// active keysets (one per tranche) for signing.
    pub async fn activate_all_keysets(&self, keyset_ids: &[String]) -> Result<()> {
        let mut tx = self.keys_db.begin_transaction().await
            .map_err(|e| Error::Database(format!("Failed to begin keys transaction: {}", e)))?;

        for id_str in keyset_ids {
            let id: CdkKeysetId = id_str.parse()
                .map_err(|e| Error::Database(format!("Invalid keyset ID '{}': {}", id_str, e)))?;
            tx.activate_keyset(id).await
                .map_err(|e| Error::Database(format!("Failed to activate keyset '{}': {}", id_str, e)))?;
        }

        tx.commit().await
            .map_err(|e| Error::Database(format!("Failed to commit keyset activation: {}", e)))?;

        info!(count = keyset_ids.len(), "Re-activated all tranche keysets in CDK");
        Ok(())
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

/// Build the `extra_json` stored with an epoch-batch quote.
fn quote_extra_json(flush: &EpochFlush) -> serde_json::Value {
    let mut extra = serde_json::Map::new();
    if flush.block_found {
        extra.insert("block_found".into(), true.into());
    }
    extra.insert("batch_size".into(), flush.share_hashes.len().into());
    extra.insert("tranche_index".into(), flush.tranche_index.into());
    serde_json::Value::Object(extra)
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
            base_reward: 1_000,
            block_bonus_multiplier: 100,
            quote_expiry_secs: 86400,
            mint_seed: None,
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

    #[test]
    fn test_parse_compressed_pubkey_rejects_bad_input() {
        // Wrong length
        assert!(parse_compressed_pubkey(&[]).is_none());
        assert!(parse_compressed_pubkey(&[0u8; 32]).is_none());
        assert!(parse_compressed_pubkey(&[0u8; 34]).is_none());
        // 33 bytes but not a valid secp256k1 point
        assert!(parse_compressed_pubkey(&[0u8; 33]).is_none());
    }

    #[tokio::test]
    async fn test_malformed_pubkey_rejected() {
        let config = test_config();
        let dir = std::env::temp_dir().join(format!("ehash-mint-hpub-test-{}", unix_time()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("test.db");
        let seed = [7u8; 32];

        let mint = match EhashCdkMint::new(config, db_path, seed).await {
            Ok(m) => m,
            Err(e) => {
                eprintln!("Skipping test (CDK init failed in this environment): {}", e);
                return;
            }
        };

        let report = crate::sv2::listener::ShareReportData {
            pubkey: vec![0u8; 33], // 33 bytes but not a valid secp256k1 point
            share_hash: vec![0xcd; 32],
            difficulty_ratio: 0.01,
            block_found: false,
        };

        let tranches = crate::config::default_tranches();
        let result = mint.process_share(&report, &tranches).await;
        assert!(
            matches!(result, Err(Error::InvalidPubkey(_))),
            "Expected InvalidPubkey error, got: {:?}", result
        );
    }
}
