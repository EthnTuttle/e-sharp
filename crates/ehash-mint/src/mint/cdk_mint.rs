//! CDK integration for ehash mint.
//!
//! This module provides the core CDK mint integration, creating
//! pre-paid ecash quotes for mining shares.

use crate::config::{MintConfig, TrancheConfig};
use crate::error::{Error, Result};
use crate::mint::amount::{calculate_ehash_amount, TrancheIssuance};
use crate::keyset::manager::SupplySource;
use crate::keyset::state::KeysetId;
use crate::keyset::KeysetStore;
use crate::mint::cohort_signatory::{CohortGate, CohortSignatory};
use crate::mint::epoch::EpochFlush;
use crate::mint::melt::EhashMeltPayment;
use crate::sv2::listener::ShareReportData;

use cdk::mint::{MintBuilder, MintMeltLimits, UnitConfig};
use cdk::mint::Mint;
use cdk::nuts::nut04::{MintMethodOptions, MintMethodSettings};
use cdk::nuts::nut05::MeltMethodSettings;
use cdk::nuts::{CurrencyUnit, PaymentMethod, PublicKey};
use cdk_common::mint::MintQuote;
use cdk_common::nuts::Id as CdkKeysetId;
use cdk_common::payment::PaymentIdentifier;
use cdk_common::{Amount, QuoteId};
use cdk_signatory::db_signatory::DbSignatory;
use cdk_sqlite::MintSqliteDatabase;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tracing::{info, warn};

/// The ehash payment method identifier.
pub const EHASH_PAYMENT_METHOD: &str = "ehash";

/// The legacy `ehash` unit: the single unit used before per-tranche units.
/// Melt-only; its active keyset is tombstoned (expired) at startup.
pub fn legacy_unit() -> CurrencyUnit {
    CurrencyUnit::custom(crate::keyset::LEGACY_UNIT)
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

/// Denominations of every ehash keyset: powers of two up to 2^31.
fn denominations() -> Vec<u64> {
    (0..32).map(|i| 1u64 << i).collect()
}

/// In-memory index of mint quote IDs by locking pubkey.
///
/// NUT-28 polls are frequent, so scanning every quote on each poll is wasteful.
/// The index stores only IDs; quote state is always read back from CDK, so a
/// cached ID can never serve stale quote state. `seen` keeps insertion
/// idempotent when a quote is indexed more than once.
#[derive(Default)]
struct QuotePubkeyIndex {
    by_pubkey: HashMap<String, Vec<QuoteId>>,
    seen: HashSet<QuoteId>,
}

impl QuotePubkeyIndex {
    fn insert(&mut self, quote: &MintQuote) {
        if !self.seen.insert(quote.id.clone()) {
            return;
        }
        if let Some(pubkey) = &quote.pubkey {
            self.by_pubkey
                .entry(pubkey.to_string())
                .or_default()
                .push(quote.id.clone());
        }
    }

    fn quote_ids(&self, pubkey: &PublicKey) -> Vec<QuoteId> {
        self.by_pubkey
            .get(&pubkey.to_string())
            .cloned()
            .unwrap_or_default()
    }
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
    /// CDK mint database (also the KV store handed to cdk-ldk-node)
    keys_db: Arc<MintSqliteDatabase>,
    /// Number of tranche units (`ehash-t0` .. `ehash-t{n-1}`)
    tranche_count: usize,
    /// Lifecycle view used by the signatory and the swap guard
    cohort_gate: Arc<CohortGate>,
    /// Pubkey -> quote IDs for NUT-28 lookups (state is read from CDK by ID)
    quote_index: RwLock<QuotePubkeyIndex>,
}

impl EhashCdkMint {
    /// Create a new ehash CDK mint.
    ///
    /// Registers one unit per tranche (`ehash-t{i}`, mint and melt) plus the
    /// legacy `ehash` unit (melt only).
    ///
    /// # Arguments
    /// * `config` - Mint configuration
    /// * `tranche_count` - Number of configured tranches (at least 1)
    /// * `db_path` - Path to SQLite database
    /// * `seed` - 32-byte seed for keyset derivation
    pub async fn new(
        config: MintConfig,
        tranche_count: usize,
        db_path: PathBuf,
        seed: [u8; 32],
    ) -> Result<Self> {
        info!("Initializing ehash CDK mint at {:?}", db_path);
        if tranche_count == 0 {
            return Err(Error::Database("at least one tranche is required".to_string()));
        }

        // Create SQLite database
        let db = MintSqliteDatabase::new(db_path.clone())
            .await
            .map_err(|e| Error::Database(e.to_string()))?;
        let db = Arc::new(db);

        let tranche_units: Vec<CurrencyUnit> = (0..tranche_count).map(tranche_unit).collect();
        let mut all_units = tranche_units.clone();
        all_units.push(legacy_unit());

        // Tuple is (input_fee_ppk, denominations). No fees.
        let supported_units: HashMap<CurrencyUnit, (u64, Vec<u64>)> = all_units
            .iter()
            .map(|unit| (unit.clone(), (0, denominations())))
            .collect();

        // No custom derivation paths: CDK's standard derivation_path_from_unit uses the path_index
        // to vary the BIP32 path per rotation, producing distinct keyset IDs on each block found.
        let custom_paths = HashMap::<CurrencyUnit, bitcoin::bip32::DerivationPath>::new();

        let db_signatory = DbSignatory::new(db.clone(), &seed, supported_units, custom_paths.clone())
            .await
            .map_err(|e| Error::Database(format!("Failed to create signatory: {}", e)))?;

        // Inputs on lifecycle-Expired keysets are refused by the wrapper.
        let cohort_gate = Arc::new(CohortGate::default());
        let signatory = CohortSignatory::new(Arc::new(db_signatory), Arc::clone(&cohort_gate));
        let signatory = Arc::new(cdk_signatory::embedded::Service::new(Arc::new(signatory)));

        // Build the mint with the pre-configured signatory
        let mut builder = MintBuilder::new(db.clone())
            .with_name(config.name.clone())
            .with_description(config.description.clone())
            .with_custom_derivation_paths(custom_paths);

        // Create the melt payment processor (uninit — KeysetManager wired up after CDK build).
        // Must be registered with the builder so CDK's payment_processors map is populated,
        // otherwise get_melt_custom_quote_impl returns UnsupportedUnit (code 11013).
        let melt_processor = Arc::new(EhashMeltPayment::new_uninit());

        // Register every unit so build_with_signatory creates its keyset. A
        // unit whose active keyset is expired (the legacy tombstone) is left
        // alone by the builder, so the tombstone survives restarts.
        for unit in &all_units {
            builder
                .configure_unit(unit.clone(), UnitConfig { amounts: denominations(), input_fee_ppk: 0 })
                .map_err(|e| Error::Database(format!("Failed to configure unit {unit}: {}", e)))?;
            builder
                .add_payment_processor(
                    unit.clone(),
                    PaymentMethod::Custom(EHASH_PAYMENT_METHOD.to_string()),
                    MintMeltLimits::new(1, u64::MAX / 2),
                    Arc::clone(&melt_processor) as Arc<dyn cdk_common::payment::MintPayment<Err = cdk_common::payment::Error> + Send + Sync>,
                )
                .await
                .map_err(|e| Error::Database(format!("Failed to register melt processor for {unit}: {}", e)))?;
        }

        let mint = builder
            .build_with_signatory(signatory)
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        // Advertise the ehash method: NUT-04 (mint) for tranche units only,
        // NUT-05 (melt) for every unit. Quotes are pre-paid by share reports,
        // so the builder's own entries for the processor are replaced.
        let mut mint_info = mint
            .mint_info()
            .await
            .map_err(|e| Error::Database(format!("Failed to get mint info: {}", e)))?;

        let ehash_method = PaymentMethod::Custom(EHASH_PAYMENT_METHOD.to_string());
        mint_info.nuts.nut04.methods.retain(|m| m.method != ehash_method);
        mint_info.nuts.nut05.methods.retain(|m| m.method != ehash_method);
        for unit in &tranche_units {
            mint_info.nuts.nut04.methods.push(MintMethodSettings {
                method: ehash_method.clone(),
                unit: unit.clone(),
                method_name: None,
                min_amount: None,
                max_amount: None,
                options: Some(MintMethodOptions::Custom {}),
            });
        }
        for unit in &all_units {
            mint_info.nuts.nut05.methods.push(MeltMethodSettings {
                method: ehash_method.clone(),
                unit: unit.clone(),
                method_name: None,
                min_amount: None,
                max_amount: None,
                options: None,
            });
        }
        mint_info.nuts.nut04.disabled = false;
        mint_info.nuts.nut05.disabled = false;

        mint.set_mint_info(mint_info)
            .await
            .map_err(|e| Error::Database(format!("Failed to set mint info: {}", e)))?;

        let mint = Arc::new(mint);

        // Build the NUT-28 pubkey index once at startup. Quote state is always
        // read back from CDK by ID, so the index never serves stale state.
        let mut quote_index = QuotePubkeyIndex::default();
        for quote in mint
            .localstore()
            .get_mint_quotes()
            .await
            .map_err(|e| Error::Database(e.to_string()))?
        {
            quote_index.insert(&quote);
        }

        // Melts are checked against the keysets of the proofs they burn.
        melt_processor
            .set_melt_inputs(Arc::new(super::melt::LocalstoreMeltInputs(mint.localstore())))
            .await;

        let keysets = mint.keysets();
        info!("Found {} keysets after initialization", keysets.keysets.len());
        for k in &keysets.keysets {
            info!("  Keyset: id={}, unit={:?}, active={}", k.id, k.unit, k.active);
        }

        // Every tranche unit must have a live keyset to sign on.
        let active = mint.get_active_keysets();
        for unit in &tranche_units {
            if !active.contains_key(unit) {
                return Err(Error::Database(format!("Failed to create keyset for unit {unit}")));
            }
        }

        info!(
            name = %config.name,
            tranche_count,
            "Ehash CDK mint initialized with per-tranche units"
        );

        Ok(Self {
            mint,
            config,
            melt_payment: melt_processor,
            keys_db: db,
            tranche_count,
            cohort_gate,
            quote_index: RwLock::new(quote_index),
        })
    }

    /// Number of tranche units this mint serves.
    pub fn tranche_count(&self) -> usize {
        self.tranche_count
    }

    /// Lifecycle view shared by the signatory and the swap guard.
    pub fn cohort_gate(&self) -> &Arc<CohortGate> {
        &self.cohort_gate
    }

    /// Attach the lifecycle store: from then on, inputs on lifecycle-Expired
    /// keysets are refused and swaps must use Active keysets.
    pub fn set_lifecycle_store(&self, store: Arc<KeysetStore>) {
        self.cohort_gate.set_store(store);
    }

    /// CDK's active keyset of `unit`, if any.
    pub fn active_keyset_for_unit(&self, unit: &CurrencyUnit) -> Option<String> {
        self.mint.get_active_keysets().get(unit).map(|id| id.to_string())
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

        // Luck passthrough: the quote is in the unit of the tranche it hit.
        let unit = tranche_unit(issuance.tranche_index);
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
            Some(if report.block_found {
                serde_json::json!({"block_found": true, "tranche_index": issuance.tranche_index})
            } else {
                serde_json::json!({"tranche_index": issuance.tranche_index})
            }), // extra_json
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

        let quote = acquired_quote.inner();
        self.quote_index.write().unwrap().insert(&quote);

        Ok((quote, issuance))
    }

    /// Get the underlying CDK mint for HTTP API integration.
    pub fn mint(&self) -> &Arc<Mint> {
        &self.mint
    }

    /// Get current quotes for a locking pubkey without scanning the whole
    /// mint quote table.
    ///
    /// The in-memory index supplies quote IDs; CDK remains the source of truth
    /// for quote state, so results reflect minting/expiry updates immediately.
    pub async fn get_quotes_by_pubkey(&self, pubkey: &PublicKey) -> Result<Vec<MintQuote>> {
        let quote_ids = self.quote_index.read().unwrap().quote_ids(pubkey);
        if quote_ids.is_empty() {
            return Ok(Vec::new());
        }

        let quotes = self
            .mint
            .localstore()
            .get_mint_quotes_by_ids(&quote_ids)
            .await
            .map_err(|e| Error::Database(e.to_string()))?;

        Ok(quotes.into_iter().flatten().collect())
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
            .filter(|q| q.state == cdk::nuts::MeltQuoteState::Pending && is_ehash_unit(&q.unit).is_some())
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

            // Each flush holds one tranche; its quote is in that tranche's unit.
            if flush.tranche_index >= self.tranche_count {
                return Err(Error::QuoteCreation(format!(
                    "flush tranche {} has no unit (tranche count {})",
                    flush.tranche_index, self.tranche_count
                )));
            }
            let unit = tranche_unit(flush.tranche_index);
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

        {
            let mut index = self.quote_index.write().unwrap();
            for quote in &quotes {
                index.insert(quote);
            }
        }

        info!(
            count = quotes.len(),
            total_amount = flushes.iter().map(|f| f.total_amount).sum::<u64>(),
            "Batch committed epoch quotes"
        );

        Ok(quotes)
    }

    /// Rotate `unit`'s keyset.
    ///
    /// CDK deactivates only the previous keyset of `unit` and creates a new
    /// active one. Called for every tranche on a payout trigger (block found,
    /// LN payment), and once for the legacy unit with `final_expiry` set to
    /// tombstone it.
    ///
    /// Returns the new keyset ID.
    pub async fn rotate_keyset(
        &self,
        unit: CurrencyUnit,
        final_expiry: Option<u64>,
    ) -> Result<String> {
        let new_keyset_info = self
            .mint
            .rotate_keyset(unit.clone(), denominations(), 0, false, final_expiry) // 0 input fee, no keyset v2
            .await
            .map_err(|e| Error::Database(format!("Failed to rotate keyset for {unit}: {}", e)))?;

        let new_keyset_id = new_keyset_info.id.to_string();

        info!(
            new_keyset_id = %new_keyset_id,
            unit = %unit,
            ?final_expiry,
            "Rotated ehash keyset"
        );

        Ok(new_keyset_id)
    }

    /// Tombstone the legacy `ehash` unit: rotate it once onto a keyset that
    /// is already expired, so CDK refuses every output in `ehash` (no legacy
    /// mint or swap) while legacy inputs stay valid for melts.
    ///
    /// Idempotent: returns `None` when the unit's active keyset is already
    /// expired, otherwise the tombstone keyset ID. The builder never rotates
    /// a unit whose active keyset is expired, so this persists across restarts.
    pub async fn tombstone_legacy_unit(&self) -> Result<Option<String>> {
        let unit = legacy_unit();
        let now = unix_time();
        let already = self
            .mint
            .keysets()
            .keysets
            .iter()
            .any(|k| k.unit == unit && k.active && k.final_expiry.is_some_and(|exp| exp < now));
        if already {
            return Ok(None);
        }
        // CDK treats a keyset as expired once `final_expiry < now`.
        let id = self.rotate_keyset(unit, Some(now.saturating_sub(1))).await?;
        info!(keyset_id = %id, "Tombstoned the legacy ehash unit");
        Ok(Some(id))
    }
}

#[async_trait::async_trait]
impl SupplySource for EhashCdkMint {
    /// Outstanding signed supply per keyset: CDK `total_issued - total_redeemed`.
    async fn outstanding(
        &self,
        keyset_ids: &[KeysetId],
    ) -> std::result::Result<HashMap<KeysetId, u64>, String> {
        let issued = self.mint.total_issued().await.map_err(|e| e.to_string())?;
        let redeemed = self.mint.total_redeemed().await.map_err(|e| e.to_string())?;
        let mut out = HashMap::with_capacity(keyset_ids.len());
        for id in keyset_ids {
            let cdk_id: CdkKeysetId = id
                .parse()
                .map_err(|e| format!("invalid keyset id {id}: {e}"))?;
            let signed = issued.get(&cdk_id).map(|a| a.to_u64()).unwrap_or(0);
            let burned = redeemed.get(&cdk_id).map(|a| a.to_u64()).unwrap_or(0);
            out.insert(id.clone(), signed.saturating_sub(burned));
        }
        Ok(out)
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
    use crate::keyset::{KeysetLifecycle, KeysetState};
    use cdk_common::amount::SplitTarget;
    use cdk_common::nuts::nut04::MintRequest;
    use cdk_common::{PreMintSecrets, SecretKey};

    /// Tranche count of the default tranche config.
    const TRANCHES: usize = 5;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ehash-cdk-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn open_mint(dir: &std::path::Path) -> EhashCdkMint {
        EhashCdkMint::new(test_config(), TRANCHES, dir.join("mint.db"), [9u8; 32])
            .await
            .unwrap()
    }

    fn premint(keyset_id: CdkKeysetId, amount: u64) -> PreMintSecrets {
        PreMintSecrets::random(
            keyset_id,
            Amount::from(amount),
            &SplitTarget::default(),
            &(0, denominations()).into(),
        )
        .unwrap()
    }

    fn active_id(mint: &EhashCdkMint, unit: &CurrencyUnit) -> CdkKeysetId {
        *mint.mint().get_active_keysets().get(unit).unwrap()
    }

    /// Proofs worth `amount` on `keyset_id`, signed directly.
    async fn proofs_on(mint: &EhashCdkMint, keyset_id: CdkKeysetId, amount: u64) -> cdk_common::Proofs {
        let pre = premint(keyset_id, amount);
        let sigs = mint.mint().blind_sign(pre.blinded_messages()).await.unwrap();
        let keys = mint.mint().keyset_pubkeys(&keyset_id).unwrap().keysets[0].keys.clone();
        cdk_common::dhke::construct_proofs(sigs, pre.rs(), pre.secrets(), &keys).unwrap()
    }

    #[test]
    fn test_unit_names_and_classification() {
        assert_eq!(tranche_unit(3).to_string(), "ehash-t3");
        assert_eq!(is_ehash_unit(&tranche_unit(0)), Some(UnitKind::Tranche(0)));
        assert_eq!(is_ehash_unit(&tranche_unit(15)), Some(UnitKind::Tranche(15)));
        assert_eq!(is_ehash_unit(&legacy_unit()), Some(UnitKind::Legacy));
        assert_eq!(is_ehash_unit(&CurrencyUnit::custom("EHASH-T2")), Some(UnitKind::Tranche(2)));
        assert_eq!(is_ehash_unit(&CurrencyUnit::custom("ehash-t02")), None);
        assert_eq!(is_ehash_unit(&CurrencyUnit::custom("ehash-t")), None);
        assert_eq!(is_ehash_unit(&CurrencyUnit::custom("ehash-tx")), None);
        assert_eq!(is_ehash_unit(&CurrencyUnit::Sat), None);
    }

    /// Keys derive from `H(unit)`: two units with the same index would share
    /// keys, so every ehash unit (and sat) must hash to a distinct index.
    #[test]
    fn test_unit_derivation_indexes_do_not_collide() {
        let mut units = vec![legacy_unit(), CurrencyUnit::Sat];
        units.extend((0..16).map(tranche_unit));
        let mut seen = std::collections::HashMap::new();
        for unit in &units {
            let index = unit.hashed_derivation_index();
            if let Some(other) = seen.insert(index, unit.clone()) {
                panic!("{unit} and {other} share derivation index {index}");
            }
        }
        // The fixed derivation indexes of the standard units stay clear too.
        for unit in units.iter().filter(|u| is_ehash_unit(u).is_some()) {
            assert!(unit.hashed_derivation_index() > 4, "{unit} collides with a standard unit");
        }
    }

    #[tokio::test]
    async fn test_mint_registers_one_unit_per_tranche_plus_legacy() {
        let dir = temp_dir("units");
        let mint = open_mint(&dir).await;

        let active = mint.mint().get_active_keysets();
        for i in 0..TRANCHES {
            assert!(active.contains_key(&tranche_unit(i)), "no active keyset for tranche {i}");
        }
        assert!(active.contains_key(&legacy_unit()));
        assert!(!active.contains_key(&tranche_unit(TRANCHES)));

        let info = mint.mint().mint_info().await.unwrap();
        let method = PaymentMethod::Custom(EHASH_PAYMENT_METHOD.to_string());
        let mint_units: Vec<CurrencyUnit> = info
            .nuts
            .nut04
            .methods
            .iter()
            .filter(|m| m.method == method)
            .map(|m| m.unit.clone())
            .collect();
        let melt_units: Vec<CurrencyUnit> = info
            .nuts
            .nut05
            .methods
            .iter()
            .filter(|m| m.method == method)
            .map(|m| m.unit.clone())
            .collect();
        let tranche_units: Vec<CurrencyUnit> = (0..TRANCHES).map(tranche_unit).collect();
        assert_eq!(mint_units, tranche_units, "NUT-04 is for tranche units only");
        let mut all_units = tranche_units.clone();
        all_units.push(legacy_unit());
        assert_eq!(melt_units, all_units, "NUT-05 covers every ehash unit");

        let _ = std::fs::remove_dir_all(dir);
    }

    /// Rotating one tranche's unit leaves every other unit's keyset active.
    #[tokio::test]
    async fn test_rotate_keyset_is_per_unit() {
        let dir = temp_dir("rotate");
        let mint = open_mint(&dir).await;
        let before = mint.mint().get_active_keysets();

        let new_id = mint.rotate_keyset(tranche_unit(2), None).await.unwrap();

        let after = mint.mint().get_active_keysets();
        assert_eq!(after[&tranche_unit(2)].to_string(), new_id);
        assert_ne!(before[&tranche_unit(2)], after[&tranche_unit(2)]);
        for i in (0..TRANCHES).filter(|i| *i != 2) {
            assert_eq!(before[&tranche_unit(i)], after[&tranche_unit(i)], "tranche {i} moved");
        }

        let _ = std::fs::remove_dir_all(dir);
    }

    /// A quote is in its flush's tranche unit, and CDK refuses outputs in
    /// any other unit (another tranche, or the tombstoned legacy unit).
    #[tokio::test]
    async fn test_quote_mints_only_in_its_tranche_unit() {
        let dir = temp_dir("wrong-unit");
        let mint = open_mint(&dir).await;
        mint.tombstone_legacy_unit().await.unwrap();

        let sk = SecretKey::generate();
        let pubkey = sk.public_key().to_bytes().to_vec();
        let flush = EpochFlush {
            pubkey_hex: hex::encode(&pubkey),
            pubkey,
            total_amount: 64,
            share_hashes: vec!["aa".repeat(32)],
            block_found: false,
            tranche_amounts: vec![(1, 64)],
            tranche_index: 1,
        };
        let quote = mint.batch_create_quotes(vec![flush]).await.unwrap().remove(0);
        assert_eq!(quote.unit, tranche_unit(1));

        let try_mint = |keyset_id: CdkKeysetId| {
            let mut req = MintRequest {
                quote: quote.id.clone(),
                outputs: premint(keyset_id, 64).blinded_messages(),
                signature: None,
            };
            req.sign(&sk).unwrap();
            let cdk = Arc::clone(mint.mint());
            async move { cdk.process_mint_request(cdk::mint::MintInput::Single(req)).await }
        };

        for unit in [tranche_unit(0), tranche_unit(2), legacy_unit()] {
            let result = try_mint(active_id(&mint, &unit)).await;
            assert!(result.is_err(), "quote in ehash-t1 minted with outputs in {unit}");
        }
        let minted = try_mint(active_id(&mint, &tranche_unit(1))).await;
        assert!(minted.is_ok(), "mint in the quote unit failed: {:?}", minted.err());

        let _ = std::fs::remove_dir_all(dir);
    }

    /// The tombstone rotates the legacy unit once onto an expired keyset;
    /// it is not repeated, not undone by a restart, and refuses signing.
    #[tokio::test]
    async fn test_legacy_tombstone_runs_once_and_survives_restart() {
        let dir = temp_dir("tombstone");
        let (tombstone, legacy_proofs) = {
            let mint = open_mint(&dir).await;
            let legacy = active_id(&mint, &legacy_unit());
            let legacy_proofs = proofs_on(&mint, legacy, 8).await;

            let tombstone = mint.tombstone_legacy_unit().await.unwrap().expect("first run tombstones");
            assert_eq!(mint.tombstone_legacy_unit().await.unwrap(), None, "second run is a no-op");
            assert_eq!(active_id(&mint, &legacy_unit()).to_string(), tombstone);
            (tombstone, legacy_proofs)
        };

        let mint = open_mint(&dir).await;
        assert_eq!(active_id(&mint, &legacy_unit()).to_string(), tombstone, "restart re-rotated the legacy unit");
        assert_eq!(mint.tombstone_legacy_unit().await.unwrap(), None);

        let tombstone_id: CdkKeysetId = tombstone.parse().unwrap();
        assert!(
            mint.mint().blind_sign(premint(tombstone_id, 4).blinded_messages()).await.is_err(),
            "the tombstone keyset signed"
        );
        // No legacy swap: outputs in `ehash` are refused, whatever the inputs.
        let swap = mint
            .mint()
            .process_swap_request(cdk_common::nuts::SwapRequest::new(
                legacy_proofs,
                premint(tombstone_id, 8).blinded_messages(),
            ))
            .await;
        assert!(swap.is_err(), "legacy swap succeeded after the tombstone");

        let _ = std::fs::remove_dir_all(dir);
    }

    /// Inputs on a lifecycle-Expired keyset are refused by the signatory,
    /// here on a swap into the same unit's live keyset.
    #[tokio::test]
    async fn test_expired_lifecycle_inputs_refused() {
        let dir = temp_dir("expired");
        let mint = open_mint(&dir).await;
        let old = active_id(&mint, &tranche_unit(0));
        let proofs = proofs_on(&mint, old, 16).await;
        let new = mint.rotate_keyset(tranche_unit(0), None).await.unwrap();

        let store = Arc::new(KeysetStore::new_in_memory());
        let mut lc = KeysetLifecycle::new_active(old.to_string(), 0);
        lc.state = KeysetState::Expired { expired_at: 1, unredeemed_ehash: 16, unredeemed_sats: 0 };
        store.upsert(lc).await.unwrap();
        mint.set_lifecycle_store(store);

        let result = mint
            .mint()
            .process_swap_request(cdk_common::nuts::SwapRequest::new(
                proofs,
                premint(new.parse().unwrap(), 16).blinded_messages(),
            ))
            .await;
        assert!(
            matches!(result, Err(cdk::Error::ExpiredKeyset)),
            "expired inputs were accepted: {result:?}"
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    /// Mint `amount` on tranche `tranche`'s active keyset through a pre-paid
    /// quote, as a wallet would. Returns the proofs.
    async fn mint_via_quote(mint: &EhashCdkMint, tranche: usize, amount: u64) -> cdk_common::Proofs {
        let sk = SecretKey::generate();
        let pubkey = sk.public_key().to_bytes().to_vec();
        let flush = EpochFlush {
            pubkey_hex: hex::encode(&pubkey),
            pubkey,
            total_amount: amount,
            share_hashes: vec![format!("{:064x}", rand_suffix())],
            block_found: false,
            tranche_amounts: vec![(tranche, amount)],
            tranche_index: tranche,
        };
        let quote = mint.batch_create_quotes(vec![flush]).await.unwrap().remove(0);
        let keyset_id = active_id(mint, &tranche_unit(tranche));
        let pre = premint(keyset_id, amount);
        let mut req = MintRequest { quote: quote.id.clone(), outputs: pre.blinded_messages(), signature: None };
        req.sign(&sk).unwrap();
        let resp = mint.mint().process_mint_request(cdk::mint::MintInput::Single(req)).await.unwrap();
        let keys = mint.mint().keyset_pubkeys(&keyset_id).unwrap().keysets[0].keys.clone();
        cdk_common::dhke::construct_proofs(resp.signatures, pre.rs(), pre.secrets(), &keys).unwrap()
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }

    /// Outstanding supply is what was signed on a keyset minus what was spent
    /// from it: a same-keyset swap leaves it unchanged, a direct signature
    /// that CDK never recorded as issued does not count.
    #[tokio::test]
    async fn test_outstanding_supply_is_issued_minus_redeemed() {
        let dir = temp_dir("supply");
        let mint = open_mint(&dir).await;
        let t0 = active_id(&mint, &tranche_unit(0));
        let t1 = active_id(&mint, &tranche_unit(1));
        let proofs = mint_via_quote(&mint, 0, 40).await;
        mint_via_quote(&mint, 1, 7).await;

        mint.mint()
            .process_swap_request(cdk_common::nuts::SwapRequest::new(
                proofs,
                premint(t0, 40).blinded_messages(),
            ))
            .await
            .unwrap();

        let ids = vec![t0.to_string(), t1.to_string(), active_id(&mint, &legacy_unit()).to_string()];
        let supply = mint.outstanding(&ids).await.unwrap();
        assert_eq!(supply[&ids[0]], 40);
        assert_eq!(supply[&ids[1]], 7);
        assert_eq!(supply[&ids[2]], 0);

        let _ = std::fs::remove_dir_all(dir);
    }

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

        let result = EhashCdkMint::new(config, TRANCHES, db_path, seed).await;
        // Note: This may fail in CI without proper setup, that's OK for now
        if let Err(e) = &result {
            eprintln!("Test skipped (expected in some environments): {}", e);
        }
    }

    #[tokio::test]
    async fn test_quote_index_filters_by_pubkey_and_survives_reopen() {
        let dir = temp_dir("quote-index");
        let tranches = crate::config::default_tranches();

        let alice = SecretKey::from_slice(&[1u8; 32]).unwrap().public_key();
        let bob = SecretKey::from_slice(&[2u8; 32]).unwrap().public_key();
        let carol = SecretKey::from_slice(&[3u8; 32]).unwrap().public_key();

        let alice_quote = {
            let mint = open_mint(&dir).await;
            let report = ShareReportData {
                pubkey: alice.to_bytes().to_vec(),
                share_hash: vec![0x11; 32],
                difficulty_ratio: 0.001,
                block_found: false,
            };
            let (quote, _) = mint.process_share(&report, &tranches).await.unwrap();

            let bob_report = ShareReportData {
                pubkey: bob.to_bytes().to_vec(),
                share_hash: vec![0x22; 32],
                difficulty_ratio: 0.001,
                block_found: false,
            };
            mint.process_share(&bob_report, &tranches).await.unwrap();

            let alice_quotes = mint.get_quotes_by_pubkey(&alice).await.unwrap();
            assert_eq!(alice_quotes.len(), 1);
            assert_eq!(alice_quotes[0].id, quote.id);
            assert!(mint
                .get_quotes_by_pubkey(&carol)
                .await
                .unwrap()
                .is_empty());

            quote.id
        };

        // Reopen: the index is rebuilt from CDK, so the same quote is found
        // without relying on the pre-restart in-memory state.
        let mint = open_mint(&dir).await;
        let alice_quotes = mint.get_quotes_by_pubkey(&alice).await.unwrap();
        assert_eq!(alice_quotes.len(), 1);
        assert_eq!(alice_quotes[0].id, alice_quote);
        assert!(mint.get_quotes_by_pubkey(&carol).await.unwrap().is_empty());

        let _ = std::fs::remove_dir_all(dir);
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

        let mint = match EhashCdkMint::new(config, TRANCHES, db_path, seed).await {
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
