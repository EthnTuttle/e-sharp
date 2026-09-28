//! In-process mint harness for tests that need a real ehash mint (CDK,
//! lifecycle, HTTP API and swap guard) but no mining stack.
//!
//! The mint is wired up with the daemon's startup sequence (see
//! `ehash_mint::EhashMint::run`) and a Lightning backend that pays every
//! invoice, so payouts and melts run end to end over HTTP. Quotes are
//! credited directly (as a share epoch flush would), and payouts are
//! triggered with [`TestMint::pay_ln`].

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use async_trait::async_trait;
use cdk_common::mint::MintQuote;
use cdk_common::nuts::{CurrencyUnit, MeltQuoteState, PaymentMethod, PublicKey};
use cdk_common::payment::{
    CreateIncomingPaymentResponse, Error as PaymentError, Event, IncomingPaymentOptions,
    MakePaymentResponse, MintPayment, OutgoingPaymentOptions, PaymentIdentifier,
    PaymentQuoteResponse, SettingsResponse, WaitPaymentResponse,
};
use cdk_common::Amount;
use ehash_cli::{ProofForMelt, StoredProof, Wallet};
use ehash_mint::config::{MintConfig, TrancheConfig};
use ehash_mint::keyset::{RotateCallback, SupplySource};
use ehash_mint::{
    legacy_unit, tranche_unit, EhashCdkMint, EpochFlush, HttpServer, KeysetLifecycle,
    KeysetLifecycleConfig, KeysetLifecycleManager, KeysetStore, QuoteManager, EHASH_PAYMENT_METHOD,
};
use ehash_tests::helpers::wait_for_mint_api;
use futures::Stream;
use tokio::task::JoinHandle;

/// Deterministic mint seed, so a restarted mint derives the same keysets.
const SEED: [u8; 32] = [7u8; 32];

/// Two tranches: t0 (weight 1) and t1 (weight 10).
pub fn tranches() -> Vec<TrancheConfig> {
    vec![
        TrancheConfig {
            floor: 1e-10,
            ceiling: 1e-4,
            base_reward: 100,
            weight: 1,
        },
        TrancheConfig {
            floor: 1e-4,
            ceiling: 1.0,
            base_reward: 10,
            weight: 10,
        },
    ]
}

fn lifecycle_config() -> KeysetLifecycleConfig {
    KeysetLifecycleConfig {
        default_min_melt_sats: 1,
        mint_fee_percent: 0.0,
        retarget_detection_enabled: false,
        ..Default::default()
    }
}

fn mint_config(port: u16) -> MintConfig {
    MintConfig {
        listen_host: "127.0.0.1".to_string(),
        listen_port: port,
        name: "ehash test mint".to_string(),
        description: "in-process test mint".to_string(),
        base_reward: 100,
        block_bonus_multiplier: 1,
        quote_expiry_secs: 86_400,
        mint_seed: None,
    }
}

/// How much of the daemon startup sequence to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boot {
    /// Only what a mint from before tranche units would have done: no
    /// lifecycle gating, no legacy migration, no tombstone.
    PreMigration,
    /// The full startup sequence of the current daemon.
    Full,
}

/// A running in-process mint.
pub struct TestMint {
    pub url: String,
    pub db_path: PathBuf,
    pub cdk: Arc<EhashCdkMint>,
    pub manager: Arc<KeysetLifecycleManager>,
    /// Legacy rows migrated at this start (`None`: already migrated, or
    /// [`Boot::PreMigration`]).
    pub migrated: Option<Vec<(String, usize)>>,
    /// The legacy tombstone keyset created at this start, if any.
    pub tombstoned: Option<String>,
    server: JoinHandle<()>,
}

impl TestMint {
    /// Open (or reopen) the mint whose database lives in `dir`, and serve
    /// its HTTP API on `port`.
    pub async fn start(dir: &Path, port: u16, boot: Boot) -> Result<Self> {
        let db_path = dir.join("mint.db");
        let config = mint_config(port);

        let store = Arc::new(KeysetStore::new(db_path.clone()).context("open keyset store")?);
        let manager = Arc::new(KeysetLifecycleManager::new(
            lifecycle_config(),
            Arc::clone(&store),
            tranches(),
        ));
        manager
            .validate_tranche_config()
            .await
            .map_err(|e| anyhow::anyhow!("tranche config: {e}"))?;

        let tranche_count = manager.tranches().len();
        let cdk = Arc::new(
            EhashCdkMint::new(config.clone(), tranche_count, db_path.clone(), SEED)
                .await
                .context("open CDK mint")?,
        );
        cdk.melt_payment()
            .set_keyset_manager(Arc::clone(&manager))
            .await;

        let quote_manager = Arc::new(QuoteManager::new(config.clone(), tranches()));
        quote_manager.set_cdk_mint(Arc::clone(&cdk)).await;

        let mut migrated = None;
        let mut tombstoned = None;
        if boot == Boot::Full {
            cdk.set_lifecycle_store(Arc::clone(manager.store()));
            manager
                .set_supply_source(Arc::clone(&cdk) as Arc<dyn SupplySource>)
                .await;
            let cdk_for_rotate = Arc::clone(&cdk);
            let rotate: RotateCallback = Box::new(move |tranche_index| {
                let cdk = Arc::clone(&cdk_for_rotate);
                Box::pin(async move {
                    cdk.rotate_keyset(tranche_unit(tranche_index), None)
                        .await
                        .map_err(|e| e.to_string())
                })
            });
            manager.set_rotate_callback(rotate).await;

            migrated = manager
                .migrate_legacy_units()
                .await
                .map_err(|e| anyhow::anyhow!("legacy migration: {e}"))?;
            let cdk_active = (0..tranche_count)
                .filter_map(|i| {
                    cdk.active_keyset_for_unit(&tranche_unit(i))
                        .map(|id| (i, id))
                })
                .collect();
            manager
                .reconcile_units(&cdk_active)
                .await
                .map_err(|e| anyhow::anyhow!("reconcile units: {e}"))?;
            tombstoned = cdk
                .tombstone_legacy_unit()
                .await
                .context("tombstone legacy unit")?;

            cdk.melt_payment()
                .set_ln_backend(
                    Arc::new(PayingLn) as Arc<dyn MintPayment<Err = PaymentError> + Send + Sync>
                )
                .await;
            cdk.reconcile_pending_melts()
                .await
                .context("reconcile melts")?;
        }

        let server = HttpServer::new(&config, Arc::clone(cdk.mint()), quote_manager)
            .with_keyset_manager(Arc::clone(&manager));
        let server = tokio::spawn(async move {
            if let Err(e) = server.run().await {
                tracing::error!("test mint HTTP server: {e}");
            }
        });

        let url = format!("http://127.0.0.1:{port}");
        wait_for_mint_api(&url, Duration::from_secs(30)).await?;
        Ok(Self {
            url,
            db_path,
            cdk,
            manager,
            migrated,
            tombstoned,
            server,
        })
    }

    /// Stop serving. The database stays on disk for a restart.
    pub async fn stop(self) {
        self.server.abort();
        let _ = self.server.await;
    }

    /// Credit `wallet` with a PAID quote of `amount` in tranche `tranche`'s
    /// unit, as a share epoch flush would. `tag` makes the quote unique.
    pub async fn credit(
        &self,
        wallet: &Wallet,
        tranche: usize,
        amount: u64,
        tag: &str,
    ) -> Result<()> {
        let pubkey = wallet.public_key_bytes().to_vec();
        self.cdk
            .batch_create_quotes(vec![EpochFlush {
                pubkey_hex: hex::encode(&pubkey),
                pubkey,
                total_amount: amount,
                share_hashes: vec![format!("share-{tag}")],
                block_found: false,
                tranche_amounts: vec![(tranche, amount)],
                tranche_index: tranche,
            }])
            .await
            .context("credit quote")?;
        Ok(())
    }

    /// Credit `wallet` with a PAID quote in the legacy `ehash` unit, as a
    /// mint from before tranche units would have. Returns the quote id.
    pub async fn credit_legacy(&self, wallet: &Wallet, amount: u64, tag: &str) -> Result<String> {
        let unit = legacy_unit();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        let pubkey = PublicKey::from_slice(&wallet.public_key_bytes())?;
        let typed = Amount::new(amount, unit.clone());
        let zero = Amount::new(0, unit.clone());
        let payment_id = format!("legacy-share-{tag}");
        let quote = MintQuote::new(
            None,
            format!("ehash:batch:{payment_id}"),
            unit.clone(),
            Some(typed.clone()),
            now + 86_400,
            PaymentIdentifier::CustomId(payment_id.clone()),
            Some(pubkey),
            zero.clone(),
            zero,
            PaymentMethod::Custom(EHASH_PAYMENT_METHOD.to_string()),
            now,
            now,
            vec![],
            vec![],
            None,
        );

        let localstore = self.cdk.mint().localstore();
        let mut tx = localstore.begin_transaction().await?;
        let mut acquired = tx.add_mint_quote(quote).await?;
        acquired.add_payment(typed, payment_id, Some(now))?;
        tx.update_mint_quote(&mut acquired).await?;
        let id = acquired.inner().id.to_string();
        tx.commit().await?;
        Ok(id)
    }

    /// A Lightning payment of `sats` arrived: rotate every tranche and pay
    /// the pool out over signed supply.
    pub async fn pay_ln(&self, sats: u64, seed: u8) -> Result<()> {
        self.manager
            .handle_ln_payment([seed; 32], sats)
            .await
            .map_err(|e| anyhow::anyhow!("LN payout: {e}"))?;
        Ok(())
    }

    /// Record a pre-tranche-units lifecycle row: `keyset_id` Active in the
    /// legacy `ehash` unit for `tranche`.
    pub async fn upsert_legacy_row(
        &self,
        keyset_id: &str,
        tranche: usize,
        credited: u64,
    ) -> Result<()> {
        let mut row = KeysetLifecycle::new_active(keyset_id.to_string(), tranche);
        row.unit = ehash_mint::keyset::LEGACY_UNIT.to_string();
        row.total_issued_ehash = credited;
        self.manager.store().upsert(row).await?;
        Ok(())
    }
}

/// A signed regtest bolt11 invoice for `sats`; `seed` makes it unique.
pub fn invoice(sats: u64, seed: u8) -> String {
    use cdk_common::bitcoin::hashes::{sha256, Hash};
    use cdk_common::bitcoin::secp256k1::{Secp256k1, SecretKey};
    use cdk_common::lightning_invoice::{Currency, InvoiceBuilder, PaymentSecret};

    let key = SecretKey::from_slice(&[0x42; 32]).unwrap();
    InvoiceBuilder::new(Currency::Regtest)
        .description("ehash test melt".to_string())
        .payment_hash(sha256::Hash::hash(&[seed]))
        .payment_secret(PaymentSecret([7u8; 32]))
        .amount_milli_satoshis(sats * 1000)
        .current_timestamp()
        .min_final_cltv_expiry_delta(144)
        .build_signed(|hash| Secp256k1::new().sign_ecdsa_recoverable(hash, &key))
        .unwrap()
        .to_string()
}

/// POST /v1/swap with `inputs` and fresh outputs of the same total on
/// `output_keyset`. Returns the HTTP status and the JSON body.
pub async fn raw_swap(
    mint_url: &str,
    inputs: &[StoredProof],
    output_keyset: &str,
) -> Result<(u16, serde_json::Value)> {
    let total: u64 = inputs.iter().map(|p| p.amount).sum();
    let outputs = cashu::nuts::nut00::PreMintSecrets::random(
        output_keyset.parse()?,
        cashu::Amount::from(total),
        &cashu::amount::SplitTarget::None,
        &ehash_cli::mint::default_fee_and_amounts(),
    )?
    .blinded_messages();
    let inputs: Vec<ProofForMelt> = inputs.iter().map(ehash_cli::stored_proof_to_melt).collect();
    let body = serde_json::json!({ "inputs": inputs, "outputs": outputs });

    let resp = reqwest::Client::new()
        .post(format!("{mint_url}/v1/swap"))
        .json(&body)
        .send()
        .await?;
    let status = resp.status().as_u16();
    let json = resp.json().await.unwrap_or(serde_json::Value::Null);
    Ok((status, json))
}

/// POST /v1/melt/ehash for `quote` with `inputs` and blank NUT-08 change
/// outputs worth `change` on `change_keyset`. Returns the HTTP status and the
/// JSON body.
pub async fn raw_melt_with_change(
    mint_url: &str,
    quote: &str,
    inputs: &[StoredProof],
    change_keyset: &str,
    change: u64,
) -> Result<(u16, serde_json::Value)> {
    let outputs = cashu::nuts::nut00::PreMintSecrets::blank(
        change_keyset.parse()?,
        cashu::Amount::from(change),
    )?
    .blinded_messages();
    let inputs: Vec<ProofForMelt> = inputs.iter().map(ehash_cli::stored_proof_to_melt).collect();
    let body = serde_json::json!({ "quote": quote, "inputs": inputs, "outputs": outputs });

    let resp = reqwest::Client::new()
        .post(format!("{mint_url}/v1/melt/ehash"))
        .json(&body)
        .send()
        .await?;
    let status = resp.status().as_u16();
    let json = resp.json().await.unwrap_or(serde_json::Value::Null);
    Ok((status, json))
}

/// Lightning backend that pays every bolt11 invoice at once.
struct PayingLn;

#[async_trait]
impl MintPayment for PayingLn {
    type Err = PaymentError;

    async fn get_settings(&self) -> Result<SettingsResponse, Self::Err> {
        Err(PaymentError::Custom("not supported".to_string()))
    }

    async fn create_incoming_payment_request(
        &self,
        _options: IncomingPaymentOptions,
    ) -> Result<CreateIncomingPaymentResponse, Self::Err> {
        Err(PaymentError::Custom("not supported".to_string()))
    }

    async fn get_payment_quote(
        &self,
        _unit: &CurrencyUnit,
        _options: OutgoingPaymentOptions,
    ) -> Result<PaymentQuoteResponse, Self::Err> {
        Err(PaymentError::Custom("no fee estimate".to_string()))
    }

    async fn make_payment(
        &self,
        _unit: &CurrencyUnit,
        options: OutgoingPaymentOptions,
    ) -> Result<MakePaymentResponse, Self::Err> {
        let OutgoingPaymentOptions::Bolt11(opts) = options else {
            return Err(PaymentError::Custom("only bolt11 is paid".to_string()));
        };
        Ok(MakePaymentResponse {
            payment_lookup_id: PaymentIdentifier::PaymentHash(*opts.bolt11.payment_hash().as_ref()),
            payment_proof: Some("00112233".to_string()),
            status: MeltQuoteState::Paid,
            total_spent: Amount::new(0, CurrencyUnit::Sat),
        })
    }

    async fn wait_payment_event(
        &self,
    ) -> Result<Pin<Box<dyn Stream<Item = Event> + Send>>, Self::Err> {
        Ok(Box::pin(futures::stream::empty()))
    }

    fn is_payment_event_stream_active(&self) -> bool {
        false
    }

    fn cancel_payment_event_stream(&self) {}

    async fn check_incoming_payment_status(
        &self,
        _payment_identifier: &PaymentIdentifier,
    ) -> Result<Vec<WaitPaymentResponse>, Self::Err> {
        Ok(vec![])
    }

    async fn check_outgoing_payment(
        &self,
        payment_identifier: &PaymentIdentifier,
    ) -> Result<MakePaymentResponse, Self::Err> {
        Ok(MakePaymentResponse {
            payment_lookup_id: payment_identifier.clone(),
            payment_proof: Some("00112233".to_string()),
            status: MeltQuoteState::Paid,
            total_spent: Amount::new(0, CurrencyUnit::Sat),
        })
    }
}
