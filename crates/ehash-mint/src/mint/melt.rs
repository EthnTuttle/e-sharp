//! Ehash melt payment processor.
//!
//! This module implements the CDK `MintPayment` trait for melting ehash tokens.
//! When a user wants to convert ehash tokens to sats, this processor:
//! 1. Validates the keyset is in Melting state
//! 2. Calculates the sat output using the keyset's ehash:sat ratio
//! 3. Reserves the sats in a per-quote redemption record
//! 4. Pays the bolt11 invoice through the LN backend
//!
//! The redemption record is the processor's memory of how each melt turned
//! out. CDK finalizes (burns the proofs) on `Paid` and compensates (returns
//! them) on `Failed`/`Unpaid`, both from `make_payment` and from
//! `check_outgoing_payment`, so this processor only reports:
//! - `Paid` when the LN backend confirmed the payment,
//! - `Failed` when no payment was dispatched, or the LN backend reported it
//!   failed,
//! - `Pending`/`Unknown` otherwise; the proofs stay reserved until a later
//!   check resolves the payment.

use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use cdk::nuts::{CurrencyUnit, MeltQuoteState};
use cdk_common::payment::{
    CreateIncomingPaymentResponse, Error as PaymentError, Event, IncomingPaymentOptions,
    MakePaymentResponse, MintPayment, OutgoingPaymentOptions, PaymentIdentifier,
    PaymentQuoteResponse, SettingsResponse, WaitPaymentResponse,
};
use cdk_common::Amount;
use futures::Stream;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

use crate::keyset::{
    KeysetLifecycleManager, MeltRedemption, MeltRedemptionState, MeltReserveOutcome,
};

use super::cdk_mint::{is_ehash_unit, legacy_unit};

/// Ehash melt payment processor.
///
/// Handles melting ehash tokens for sats by validating keyset state,
/// calculating conversion ratios, and delegating LN payments.
pub struct EhashMeltPayment {
    /// Keyset lifecycle manager for validation and tracking.
    /// Uses RwLock<Option<...>> to allow late initialization: the processor
    /// is registered with the CDK builder before the KeysetManager exists,
    /// then wired up via set_keyset_manager() once it's available.
    keyset_manager: RwLock<Option<Arc<KeysetLifecycleManager>>>,
    /// Optional LN backend for actual sat payments
    /// If None, melt operations are not supported (dry-run only)
    ln_backend: RwLock<Option<Arc<dyn MintPayment<Err = PaymentError> + Send + Sync>>>,
    /// Looks up the keysets of the proofs a melt quote is spending. The melt
    /// request names the keyset whose payout is debited; without this lookup
    /// any ehash proofs could claim any Melting keyset's slice.
    melt_inputs: RwLock<Option<Arc<dyn MeltInputs>>>,
}

/// Source of the keyset ids and amounts of the proofs a melt quote spends.
///
/// CDK stores the melt inputs, tagged with the quote id, before it calls
/// `make_payment`, so the lookup sees exactly the proofs being burned.
#[async_trait]
pub trait MeltInputs: Send + Sync {
    /// `(keyset id, amount)` of every input proof reserved for `quote_id`.
    async fn input_proofs(
        &self,
        quote_id: &cdk_common::QuoteId,
    ) -> Result<Vec<(String, u64)>, String>;
}

/// [`MeltInputs`] backed by the CDK mint database.
pub struct LocalstoreMeltInputs(pub cdk_common::database::DynMintDatabase);

#[async_trait]
impl MeltInputs for LocalstoreMeltInputs {
    async fn input_proofs(
        &self,
        quote_id: &cdk_common::QuoteId,
    ) -> Result<Vec<(String, u64)>, String> {
        let ys = self
            .0
            .get_proof_ys_by_quote_id(quote_id)
            .await
            .map_err(|e| format!("failed to load melt inputs: {e}"))?;
        let proofs = self
            .0
            .get_proofs_by_ys(&ys)
            .await
            .map_err(|e| format!("failed to load melt inputs: {e}"))?;
        proofs
            .into_iter()
            .map(|p| {
                p.map(|p| (p.keyset_id.to_string(), u64::from(p.amount)))
                    .ok_or_else(|| "melt input proof missing from the store".to_string())
            })
            .collect()
    }
}

impl EhashMeltPayment {
    /// Create a new ehash melt payment processor with no keyset manager yet.
    /// Call `set_keyset_manager()` before any melt operations.
    pub fn new_uninit() -> Self {
        Self {
            keyset_manager: RwLock::new(None),
            ln_backend: RwLock::new(None),
            melt_inputs: RwLock::new(None),
        }
    }

    /// Create a new ehash melt payment processor.
    pub fn new(keyset_manager: Arc<KeysetLifecycleManager>) -> Self {
        Self {
            keyset_manager: RwLock::new(Some(keyset_manager)),
            ln_backend: RwLock::new(None),
            melt_inputs: RwLock::new(None),
        }
    }

    /// Wire up the keyset manager after CDK mint construction.
    pub async fn set_keyset_manager(&self, manager: Arc<KeysetLifecycleManager>) {
        *self.keyset_manager.write().await = Some(manager);
    }

    /// Wire up the lookup of melt input keysets. Until set, every melt is
    /// refused: the payout keyset cannot be checked against the inputs.
    pub async fn set_melt_inputs(&self, inputs: Arc<dyn MeltInputs>) {
        *self.melt_inputs.write().await = Some(inputs);
    }

    /// Check that every input proof of the melt is on `keyset_id`, the keyset
    /// whose payout the melt debits, and that the inputs add up to exactly
    /// `ehash_amount`.
    ///
    /// Exactness matters: CDK would sign any surplus as NUT-08 change on the
    /// unit's Active keyset, moving a Melting cohort's proofs into the next
    /// cohort and diluting its payout, which the swap guard exists to stop.
    /// ehash keysets charge no input fee and quotes carry no fee reserve, so
    /// an honest melt never has change.
    async fn check_inputs(
        &self,
        quote_id: &cdk_common::QuoteId,
        keyset_id: &str,
        ehash_amount: u64,
    ) -> Result<(), String> {
        let Some(inputs) = self.melt_inputs.read().await.clone() else {
            return Err("melt input lookup not initialized".to_string());
        };
        let proofs = inputs.input_proofs(quote_id).await?;
        if proofs.is_empty() {
            return Err("melt has no recorded input proofs".to_string());
        }
        if let Some((other, _)) = proofs.iter().find(|(id, _)| id.as_str() != keyset_id) {
            return Err(format!(
                "melt inputs on keyset {other} cannot redeem keyset {keyset_id}'s payout"
            ));
        }
        let total = proofs
            .iter()
            .try_fold(0u64, |acc, (_, amount)| acc.checked_add(*amount));
        if total != Some(ehash_amount) {
            return Err(format!(
                "melt inputs total {} but the quote is for {ehash_amount}; \
                 ehash melts must be exact (no change)",
                total.map_or_else(|| "an overflowing amount".to_string(), |t| t.to_string())
            ));
        }
        Ok(())
    }

    /// Set the LN backend for actual sat payments.
    pub async fn set_ln_backend(
        &self,
        backend: Arc<dyn MintPayment<Err = PaymentError> + Send + Sync>,
    ) {
        let mut ln = self.ln_backend.write().await;
        *ln = Some(backend);
    }

    /// Parse all fields from the melt request string.
    ///
    /// CDK stores only `request` in the quote (extra_json is discarded after get_payment_quote).
    /// We encode all needed data as a JSON object in the request field:
    ///   `{"keyset_id":"...","ehash_amount":N,"bolt11":"..."}`
    ///
    /// Returns (keyset_id, ehash_amount, bolt11_option).
    fn parse_request_fields(
        request: &str,
        extra_json: Option<&str>,
    ) -> Option<(String, u64, Option<String>)> {
        // Try JSON request (used when CDK calls make_payment — extra_json is None)
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(request) {
            let keyset_id = v.get("keyset_id")?.as_str()?.to_string();
            let ehash_amount = v.get("ehash_amount")?.as_u64()?;
            let bolt11 = v.get("bolt11").and_then(|b| b.as_str()).map(String::from);
            return Some((keyset_id, ehash_amount, bolt11));
        }
        // Fallback: plain keyset_id — ehash_amount and bolt11 come from extra_json
        // (used by legacy or direct calls that haven't switched to JSON request)
        let keyset_id = if let Some(id) = request.strip_prefix("keyset:") {
            id.to_string()
        } else {
            request.to_string()
        };
        let extra = extra_json.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
        let ehash_amount = extra
            .as_ref()
            .and_then(|v| v.get("ehash_amount")?.as_u64())?;
        let bolt11 = extra
            .as_ref()
            .and_then(|v| v.get("bolt11")?.as_str().map(String::from));
        Some((keyset_id, ehash_amount, bolt11))
    }
}

impl std::fmt::Debug for EhashMeltPayment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EhashMeltPayment")
            .field(
                "has_ln_backend",
                &self
                    .ln_backend
                    .try_read()
                    .map(|g| g.is_some())
                    .unwrap_or(false),
            )
            .finish()
    }
}

#[async_trait]
impl MintPayment for EhashMeltPayment {
    type Err = PaymentError;

    async fn get_settings(&self) -> Result<SettingsResponse, Self::Err> {
        // Ehash supports custom melt method
        let mut custom = std::collections::HashMap::new();
        custom.insert(
            "ehash".to_string(),
            serde_json::json!({
                "description": "Melt ehash tokens for sats",
                "requires_ln_backend": true
            })
            .to_string(),
        );

        Ok(SettingsResponse {
            unit: "ehash".to_string(),
            bolt11: None,
            bolt12: None,
            onchain: None,
            custom,
        })
    }

    async fn create_incoming_payment_request(
        &self,
        _options: IncomingPaymentOptions,
    ) -> Result<CreateIncomingPaymentResponse, Self::Err> {
        // Ehash doesn't support incoming payments via this processor
        // Incoming ehash is handled via share reports
        Err(PaymentError::Custom(
            "Ehash incoming payments are handled via share reports".to_string(),
        ))
    }

    async fn get_payment_quote(
        &self,
        unit: &CurrencyUnit,
        options: OutgoingPaymentOptions,
    ) -> Result<PaymentQuoteResponse, Self::Err> {
        // Validate this is an ehash unit request
        if is_ehash_unit(unit).is_none() {
            return Err(PaymentError::Custom(format!(
                "EhashMeltPayment only handles ehash units, got {:?}",
                unit
            )));
        }

        let (quote_id, (keyset_id, ehash_amount, bolt11_request)) = match options {
            OutgoingPaymentOptions::Custom(ref custom) => (
                custom.quote_id.clone(),
                Self::parse_request_fields(&custom.request, custom.extra_json.as_deref())
                    .ok_or_else(|| {
                        PaymentError::Custom(
                            "Missing keyset_id or ehash_amount in melt request".to_string(),
                        )
                    })?,
            ),
            _ => {
                return Err(PaymentError::Custom(
                    "EhashMeltPayment only handles Custom payment options".to_string(),
                ));
            }
        };

        // Get keyset manager reference
        let manager_guard = self.keyset_manager.read().await;
        let manager = manager_guard
            .as_ref()
            .ok_or_else(|| PaymentError::Custom("keyset manager not initialized".to_string()))?;

        // The keyset debited must be in the quote's unit. The per-keyset input
        // check at payment time still applies: one unit spans cohorts with
        // different ratios.
        Self::check_keyset_unit(manager, &keyset_id, unit)
            .await
            .map_err(PaymentError::Custom)?;

        // Get keyset melt info
        let melt_info = manager
            .get_melt_info(&keyset_id)
            .await
            .map_err(|e| PaymentError::Custom(format!("Failed to get melt info: {}", e)))?
            .ok_or_else(|| {
                PaymentError::Custom(format!("Keyset {} is not in Melting state", keyset_id))
            })?;

        // Calculate sat amount from ehash
        let sat_amount = (ehash_amount as f64 * melt_info.ehash_to_sat_ratio) as u64;

        debug!(
            keyset_id = %keyset_id,
            ehash_amount = ehash_amount,
            sat_amount = sat_amount,
            ratio = melt_info.ehash_to_sat_ratio,
            "Calculated melt quote"
        );

        // Validate minimum melt
        if sat_amount < melt_info.min_melt_sats {
            return Err(PaymentError::Custom(format!(
                "Melt output {} sats below minimum {} sats",
                sat_amount, melt_info.min_melt_sats
            )));
        }

        // Validate remaining liquidity
        if sat_amount > melt_info.remaining_sats {
            return Err(PaymentError::Custom(format!(
                "Melt output {} sats exceeds remaining {} sats",
                sat_amount, melt_info.remaining_sats
            )));
        }

        // Check block-based expiry
        let current_height = manager
            .latest_chain_tip()
            .await
            .map(|(h, _)| h)
            .unwrap_or(0);
        if current_height > melt_info.expires_at_height {
            return Err(PaymentError::Custom(format!(
                "Keyset {} melt window has expired (current block {} > expiry block {})",
                keyset_id, current_height, melt_info.expires_at_height
            )));
        }

        // Drop guard before acquiring other locks
        drop(manager_guard);

        // If we have a bolt11 request and LN backend, get the actual fee estimate.
        // CdkLdkNode::get_payment_quote() only handles Bolt11 options (not Custom),
        // so we construct Bolt11 options from the invoice string.
        let fee_sats = if let (Some(invoice_str), Some(ln)) = (
            bolt11_request.as_ref(),
            self.ln_backend.read().await.as_ref(),
        ) {
            match invoice_str.parse::<cdk_common::Bolt11Invoice>() {
                Ok(bolt11) => {
                    let bolt11_opts = cdk_common::payment::Bolt11OutgoingPaymentOptions {
                        bolt11,
                        melt_options: None,
                        max_fee_amount: None,
                        timeout_secs: None,
                        quote_id: cdk_common::QuoteId::new(),
                    };
                    match ln
                        .get_payment_quote(
                            &CurrencyUnit::Sat,
                            cdk_common::payment::OutgoingPaymentOptions::Bolt11(Box::new(
                                bolt11_opts,
                            )),
                        )
                        .await
                    {
                        Ok(quote_resp) => quote_resp.fee.value(),
                        Err(e) => {
                            warn!(error = %e, "Failed to get LN routing fee estimate, defaulting to 0");
                            0u64
                        }
                    }
                }
                Err(e) => {
                    warn!(error = %e, "Failed to parse bolt11 invoice for fee estimation, defaulting to 0");
                    0u64
                }
            }
        } else {
            0u64
        };

        // Return quote in ehash unit (the amount of ehash being melted).
        // fee must be 0 ehash: CDK checks inputs == amount + fee_reserve + change,
        // all in ehash units. LN routing fees are absorbed by the ehash:sat ratio,
        // not charged as additional token fee.
        let _ = fee_sats; // computed above for informational purposes only
        Ok(PaymentQuoteResponse {
            // The CDK quote id is the one key unique per melt; every later
            // make_payment/check_outgoing_payment resolves through it.
            request_lookup_id: Some(PaymentIdentifier::QuoteId(quote_id)),
            amount: Amount::new(ehash_amount, unit.clone()),
            fee: Amount::new(0, unit.clone()),
            state: MeltQuoteState::Unpaid,
            extra_json: None,
            estimated_blocks: None,
            fee_options: None,
        })
    }

    async fn make_payment(
        &self,
        unit: &CurrencyUnit,
        options: OutgoingPaymentOptions,
    ) -> Result<MakePaymentResponse, Self::Err> {
        // Errors returned before a redemption record exists are safe: CDK
        // re-checks the quote, finds no record, and gets `Failed`.
        if is_ehash_unit(unit).is_none() {
            return Err(PaymentError::Custom(format!(
                "EhashMeltPayment only handles ehash units, got {:?}",
                unit
            )));
        }
        let OutgoingPaymentOptions::Custom(custom) = options else {
            return Err(PaymentError::Custom(
                "EhashMeltPayment only handles Custom payment options".to_string(),
            ));
        };
        let quote_id = custom.quote_id.clone();
        let manager = self.manager().await?;

        // A quote that already has a live record was dispatched (or paid)
        // before: never send it again, report what it came to.
        if let Some(record) = manager
            .get_melt_redemption(&quote_id.to_string())
            .await
            .map_err(|e| PaymentError::Custom(format!("Failed to read melt record: {}", e)))?
        {
            if record.state.is_live() {
                info!(quote_id = %quote_id, state = ?record.state, "Melt already recorded; reconciling instead of paying again");
                return Ok(self.reconcile(&manager, &quote_id, unit, record).await);
            }
        }

        let Some((keyset_id, ehash_amount, bolt11_request)) =
            Self::parse_request_fields(&custom.request, custom.extra_json.as_deref())
        else {
            warn!(quote_id = %quote_id, "Melt request is missing keyset_id or ehash_amount");
            return Ok(Self::response(
                &quote_id,
                unit,
                MeltQuoteState::Failed,
                None,
                0,
            ));
        };

        // The request names the keyset to debit; the proofs being burned must
        // be on it, or cheap proofs could drain another keyset's payout. They
        // must also be exact, or the surplus comes back as change on the
        // Active keyset.
        let checked_inputs = match Self::check_keyset_unit(&manager, &keyset_id, unit).await {
            Ok(()) => self.check_inputs(&quote_id, &keyset_id, ehash_amount).await,
            Err(reason) => Err(reason),
        };
        if let Err(reason) = checked_inputs {
            return Ok(self
                .reject(
                    &manager,
                    &quote_id,
                    unit,
                    &keyset_id,
                    ehash_amount,
                    0,
                    &reason,
                )
                .await);
        }

        let checked = match self
            .validate_melt(
                &manager,
                &keyset_id,
                ehash_amount,
                bolt11_request.as_deref(),
            )
            .await
        {
            Ok(checked) => checked,
            Err((sat_amount, reason)) => {
                return Ok(self
                    .reject(
                        &manager,
                        &quote_id,
                        unit,
                        &keyset_id,
                        ehash_amount,
                        sat_amount,
                        &reason,
                    )
                    .await);
            }
        };
        let ValidatedMelt {
            sat_amount,
            bolt11,
            ln,
        } = checked;
        let payment_hash = *bolt11.payment_hash().as_ref();
        let q = quote_id.to_string();

        // Reserve liquidity and write the record BEFORE paying, so concurrent
        // melts cannot overdraw the keyset and a crash leaves a trace.
        let outcome = match manager
            .reserve_melt(&q, &keyset_id, ehash_amount, sat_amount, &payment_hash)
            .await
        {
            Ok(outcome) => outcome,
            Err(e) => {
                // A failed transaction reserved nothing.
                error!(quote_id = %quote_id, error = %e, "Failed to reserve melt liquidity");
                return Ok(Self::response(
                    &quote_id,
                    unit,
                    MeltQuoteState::Failed,
                    None,
                    0,
                ));
            }
        };
        match outcome {
            MeltReserveOutcome::Reserved => {}
            MeltReserveOutcome::Existing(record) => {
                return Ok(self.reconcile(&manager, &quote_id, unit, record).await);
            }
            MeltReserveOutcome::Insufficient => {
                warn!(quote_id = %quote_id, sat_amount, "Insufficient liquidity for melt");
                return Ok(Self::response(
                    &quote_id,
                    unit,
                    MeltQuoteState::Failed,
                    None,
                    0,
                ));
            }
            MeltReserveOutcome::DuplicateHash => {
                warn!(quote_id = %quote_id, "Invoice is already being paid by another melt");
                return Ok(Self::response(
                    &quote_id,
                    unit,
                    MeltQuoteState::Failed,
                    None,
                    0,
                ));
            }
        }

        match manager.mark_melt_dispatching(&q).await {
            Ok(true) => {}
            other => {
                // Nothing was sent: release the reservation and fail cleanly.
                error!(quote_id = %quote_id, result = ?other, "Could not mark melt dispatching");
                if let Err(e) = manager.fail_melt(&q, "could not mark dispatching").await {
                    error!(quote_id = %quote_id, error = %e, "Failed to release melt reservation");
                }
                return Ok(Self::response(
                    &quote_id,
                    unit,
                    MeltQuoteState::Failed,
                    None,
                    0,
                ));
            }
        }

        info!(
            quote_id = %quote_id,
            keyset_id = %keyset_id,
            sat_amount,
            "Paying LN invoice for ehash melt (liquidity reserved)"
        );

        let bolt11_options = cdk_common::payment::Bolt11OutgoingPaymentOptions {
            bolt11,
            melt_options: None,
            max_fee_amount: Some(Amount::new(sat_amount / 100, CurrencyUnit::Sat)),
            timeout_secs: Some(60),
            quote_id: quote_id.clone(),
        };
        let ln_result = ln
            .make_payment(
                &CurrencyUnit::Sat,
                OutgoingPaymentOptions::Bolt11(Box::new(bolt11_options)),
            )
            .await;

        let response = match ln_result {
            Ok(resp) => {
                info!(quote_id = %quote_id, status = ?resp.status, "LN payment returned");
                self.apply_ln_status(
                    &manager,
                    &quote_id,
                    unit,
                    ehash_amount,
                    resp.status,
                    resp.payment_proof,
                )
                .await
            }
            Err(e) => {
                // The send may still settle (e.g. LDK PersistenceFailed):
                // keep the reservation and let a later check resolve it.
                warn!(
                    quote_id = %quote_id,
                    error = %e,
                    "LN payment outcome unknown; keeping the reservation until it resolves"
                );
                Self::response(&quote_id, unit, MeltQuoteState::Unknown, None, 0)
            }
        };
        Ok(response)
    }

    async fn wait_payment_event(
        &self,
    ) -> Result<Pin<Box<dyn Stream<Item = Event> + Send>>, Self::Err> {
        // Ehash doesn't have external payment events
        // Return an empty stream
        Ok(Box::pin(futures::stream::empty()))
    }

    fn is_payment_event_stream_active(&self) -> bool {
        false
    }

    fn cancel_payment_event_stream(&self) {
        // No-op
    }

    async fn check_incoming_payment_status(
        &self,
        _payment_identifier: &PaymentIdentifier,
    ) -> Result<Vec<WaitPaymentResponse>, Self::Err> {
        // Ehash incoming payments are handled via share reports
        Ok(vec![])
    }

    async fn check_outgoing_payment(
        &self,
        payment_identifier: &PaymentIdentifier,
    ) -> Result<MakePaymentResponse, Self::Err> {
        // Nothing was spent, so the unit of the zero amount does not matter.
        let unknown = || MakePaymentResponse {
            payment_lookup_id: payment_identifier.clone(),
            payment_proof: None,
            status: MeltQuoteState::Unknown,
            total_spent: Amount::new(0, legacy_unit()),
        };
        let Ok(manager) = self.manager().await else {
            return Ok(unknown());
        };

        let lookup = match payment_identifier {
            PaymentIdentifier::QuoteId(q) => manager.get_melt_redemption(&q.to_string()).await,
            PaymentIdentifier::PaymentHash(h) => manager.get_melt_redemption_by_hash(h).await,
            other => {
                // Quotes created before the redemption ledger carry a
                // `keyset:amount` CustomId that says nothing about the payout.
                // Leave them pending for an operator to reconcile by hand.
                warn!(payment_identifier = %other, "Melt status check with a legacy identifier; reporting Unknown");
                return Ok(unknown());
            }
        };
        let record = match lookup {
            Ok(record) => record,
            Err(e) => {
                error!(payment_identifier = %payment_identifier, error = %e, "Failed to read melt record");
                return Ok(unknown());
            }
        };

        let Some(record) = record else {
            // The record is written before any dispatch, and CDK serializes
            // dispatch and reconciliation per quote: no record for a quote
            // means nothing was paid. A bare hash proves nothing either way.
            return Ok(match payment_identifier {
                PaymentIdentifier::QuoteId(q) => {
                    debug!(quote_id = %q, "No melt record; nothing was paid");
                    Self::response(q, &legacy_unit(), MeltQuoteState::Failed, None, 0)
                }
                _ => unknown(),
            });
        };

        let Ok(quote_id) = record.quote_id.parse::<cdk_common::QuoteId>() else {
            error!(quote_id = %record.quote_id, "Melt record has an unparseable quote id");
            return Ok(unknown());
        };
        // Amounts are in the unit of the keyset the melt debits. A record for
        // a keyset without a lifecycle row was rejected before reserving
        // anything, so it reports zero spent and the unit does not matter.
        let unit = Self::keyset_unit(&manager, &record.keyset_id)
            .await
            .unwrap_or_else(legacy_unit);
        Ok(self.reconcile(&manager, &quote_id, &unit, record).await)
    }
}

/// A melt request that passed every pre-dispatch check.
struct ValidatedMelt {
    sat_amount: u64,
    bolt11: cdk_common::Bolt11Invoice,
    ln: LnBackend,
}

type LnBackend = Arc<dyn MintPayment<Err = PaymentError> + Send + Sync>;

impl EhashMeltPayment {
    async fn manager(&self) -> Result<Arc<KeysetLifecycleManager>, PaymentError> {
        self.keyset_manager
            .read()
            .await
            .clone()
            .ok_or_else(|| PaymentError::Custom("keyset manager not initialized".to_string()))
    }

    /// Currency unit of `keyset_id`, from its lifecycle row.
    async fn keyset_unit(
        manager: &KeysetLifecycleManager,
        keyset_id: &str,
    ) -> Option<CurrencyUnit> {
        manager
            .store()
            .get(&keyset_id.to_string())
            .await
            .map(|lc| CurrencyUnit::custom(lc.unit))
    }

    /// Check that `keyset_id` is in `unit`, the melt quote's unit.
    async fn check_keyset_unit(
        manager: &KeysetLifecycleManager,
        keyset_id: &str,
        unit: &CurrencyUnit,
    ) -> Result<(), String> {
        match Self::keyset_unit(manager, keyset_id).await {
            Some(keyset_unit) if &keyset_unit == unit => Ok(()),
            Some(keyset_unit) => Err(format!(
                "keyset {keyset_id} is in unit {keyset_unit}, not the quote unit {unit}"
            )),
            None => Err(format!("Keyset {keyset_id} is not in Melting state")),
        }
    }

    fn response(
        quote_id: &cdk_common::QuoteId,
        unit: &CurrencyUnit,
        status: MeltQuoteState,
        payment_proof: Option<String>,
        ehash_spent: u64,
    ) -> MakePaymentResponse {
        MakePaymentResponse {
            payment_lookup_id: PaymentIdentifier::QuoteId(quote_id.clone()),
            payment_proof,
            status,
            total_spent: Amount::new(ehash_spent, unit.clone()),
        }
    }

    /// Every check that can refuse a melt before liquidity is touched. On
    /// failure returns the computed sat amount (0 if unknown) and a reason.
    async fn validate_melt(
        &self,
        manager: &KeysetLifecycleManager,
        keyset_id: &str,
        ehash_amount: u64,
        bolt11_request: Option<&str>,
    ) -> Result<ValidatedMelt, (u64, String)> {
        let melt_info = match manager.get_melt_info(&keyset_id.to_string()).await {
            Ok(Some(info)) => info,
            Ok(None) => return Err((0, format!("Keyset {} is not in Melting state", keyset_id))),
            Err(e) => return Err((0, format!("Failed to get melt info: {}", e))),
        };
        let sat_amount = (ehash_amount as f64 * melt_info.ehash_to_sat_ratio) as u64;

        if sat_amount < melt_info.min_melt_sats {
            return Err((
                sat_amount,
                format!(
                    "Melt output {} sats below minimum {} sats",
                    sat_amount, melt_info.min_melt_sats
                ),
            ));
        }
        if sat_amount > melt_info.remaining_sats {
            return Err((
                sat_amount,
                format!(
                    "Melt output {} sats exceeds remaining {} sats",
                    sat_amount, melt_info.remaining_sats
                ),
            ));
        }
        let current_height = manager
            .latest_chain_tip()
            .await
            .map(|(h, _)| h)
            .unwrap_or(0);
        if current_height > melt_info.expires_at_height {
            return Err((
                sat_amount,
                format!(
                    "Keyset {} melt window has expired (current block {} > expiry block {})",
                    keyset_id, current_height, melt_info.expires_at_height
                ),
            ));
        }

        // A melt without an invoice would burn ehash and pay nobody.
        let Some(bolt11_str) = bolt11_request else {
            return Err((sat_amount, "bolt11 invoice required".to_string()));
        };
        let bolt11: cdk_common::Bolt11Invoice = bolt11_str
            .parse()
            .map_err(|e| (sat_amount, format!("Invalid bolt11 invoice: {}", e)))?;
        match bolt11.amount_milli_satoshis() {
            Some(msat) if msat / 1000 == sat_amount => {}
            Some(msat) => {
                return Err((
                    sat_amount,
                    format!(
                        "Invoice amount {} sats doesn't match expected {} sats",
                        msat / 1000,
                        sat_amount
                    ),
                ));
            }
            None => {
                return Err((
                    sat_amount,
                    "Amountless invoices are not supported".to_string(),
                ))
            }
        }

        let Some(ln) = self.ln_backend.read().await.clone() else {
            return Err((
                sat_amount,
                "Lightning backend not available for melt payout".to_string(),
            ));
        };

        Ok(ValidatedMelt {
            sat_amount,
            bolt11,
            ln,
        })
    }

    /// Refuse a melt before any reservation. The record makes a later check
    /// answer `Failed` too.
    #[allow(clippy::too_many_arguments)]
    async fn reject(
        &self,
        manager: &KeysetLifecycleManager,
        quote_id: &cdk_common::QuoteId,
        unit: &CurrencyUnit,
        keyset_id: &str,
        ehash_amount: u64,
        sat_amount: u64,
        reason: &str,
    ) -> MakePaymentResponse {
        warn!(quote_id = %quote_id, keyset_id, reason, "Melt rejected before dispatch");
        if let Err(e) = manager
            .reject_melt(
                &quote_id.to_string(),
                &keyset_id.to_string(),
                ehash_amount,
                sat_amount,
                reason,
            )
            .await
        {
            // Without a record a check still answers Failed.
            warn!(quote_id = %quote_id, error = %e, "Failed to record rejected melt");
        }
        Self::response(quote_id, unit, MeltQuoteState::Failed, None, 0)
    }

    /// Apply a status the LN backend reported for a dispatched melt.
    async fn apply_ln_status(
        &self,
        manager: &KeysetLifecycleManager,
        quote_id: &cdk_common::QuoteId,
        unit: &CurrencyUnit,
        ehash_amount: u64,
        status: MeltQuoteState,
        payment_proof: Option<String>,
    ) -> MakePaymentResponse {
        let q = quote_id.to_string();
        match status {
            MeltQuoteState::Paid => {
                if let Err(e) = manager.settle_melt_paid(&q, payment_proof.as_deref()).await {
                    error!(quote_id = %quote_id, error = %e, "Paid melt could not be recorded as paid");
                }
                Self::response(
                    quote_id,
                    unit,
                    MeltQuoteState::Paid,
                    payment_proof,
                    ehash_amount,
                )
            }
            MeltQuoteState::Failed | MeltQuoteState::Unpaid => {
                if let Err(e) = manager.fail_melt(&q, "LN payment failed").await {
                    // The reservation stays held (sats are never over-paid);
                    // a later check retries the release.
                    error!(quote_id = %quote_id, error = %e, "Failed to release melt reservation");
                }
                Self::response(quote_id, unit, MeltQuoteState::Failed, None, 0)
            }
            MeltQuoteState::Pending => {
                if let Err(e) = manager.mark_melt_pending(&q).await {
                    warn!(quote_id = %quote_id, error = %e, "Failed to mark melt pending");
                }
                Self::response(quote_id, unit, MeltQuoteState::Pending, None, 0)
            }
            MeltQuoteState::Unknown => {
                Self::response(quote_id, unit, MeltQuoteState::Unknown, None, 0)
            }
        }
    }

    /// Report (and, where the LN backend now knows, settle) a recorded melt.
    async fn reconcile(
        &self,
        manager: &KeysetLifecycleManager,
        quote_id: &cdk_common::QuoteId,
        unit: &CurrencyUnit,
        record: MeltRedemption,
    ) -> MakePaymentResponse {
        match record.state {
            MeltRedemptionState::Paid => Self::response(
                quote_id,
                unit,
                MeltQuoteState::Paid,
                record.payment_proof,
                record.ehash_amount,
            ),
            MeltRedemptionState::Failed | MeltRedemptionState::Rejected => {
                Self::response(quote_id, unit, MeltQuoteState::Failed, None, 0)
            }
            MeltRedemptionState::Reserved => {
                // Reserved but never marked dispatching: the LN backend was
                // never called, so the payment cannot settle.
                match manager
                    .fail_melt(&record.quote_id, "never dispatched")
                    .await
                {
                    Ok(_) => Self::response(quote_id, unit, MeltQuoteState::Failed, None, 0),
                    Err(e) => {
                        error!(quote_id = %quote_id, error = %e, "Failed to release undispatched melt");
                        Self::response(quote_id, unit, MeltQuoteState::Unknown, None, 0)
                    }
                }
            }
            MeltRedemptionState::Dispatching | MeltRedemptionState::Pending => {
                let Some(ln) = self.ln_backend.read().await.clone() else {
                    return Self::response(quote_id, unit, MeltQuoteState::Unknown, None, 0);
                };
                let Some(hash) = record.payment_hash else {
                    error!(quote_id = %quote_id, "Dispatched melt has no payment hash");
                    return Self::response(quote_id, unit, MeltQuoteState::Unknown, None, 0);
                };
                match ln
                    .check_outgoing_payment(&PaymentIdentifier::PaymentHash(hash))
                    .await
                {
                    Ok(resp) => {
                        debug!(quote_id = %quote_id, status = ?resp.status, "LN payment status");
                        self.apply_ln_status(
                            manager,
                            quote_id,
                            unit,
                            record.ehash_amount,
                            resp.status,
                            resp.payment_proof,
                        )
                        .await
                    }
                    Err(e) => {
                        // Not-found is not proof of failure: LDK can lose its
                        // payment-store write after the payment was accepted.
                        warn!(quote_id = %quote_id, error = %e, "LN payment status unavailable");
                        Self::response(quote_id, unit, MeltQuoteState::Unknown, None, 0)
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyset::state::KeysetLifecycle;
    use crate::keyset::{KeysetLifecycleConfig, KeysetStore, MeltReserveOutcome};
    use crate::mint::cdk_mint::{tranche_unit, EHASH_PAYMENT_METHOD};
    use cdk_common::payment::{CustomOutgoingPaymentOptions, OutgoingPaymentOptions};

    fn test_config() -> KeysetLifecycleConfig {
        KeysetLifecycleConfig {
            melting_expiry_blocks: 144,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn test_parse_request_fields() {
        // JSON format (used at make_payment time — no extra_json)
        let json_req = r#"{"keyset_id":"abc123","ehash_amount":42,"bolt11":"lnbcrt..."}"#;
        let (kid, amt, bolt) = EhashMeltPayment::parse_request_fields(json_req, None).unwrap();
        assert_eq!(kid, "abc123");
        assert_eq!(amt, 42);
        assert_eq!(bolt, Some("lnbcrt...".to_string()));

        // Plain keyset_id with extra_json (legacy / get_payment_quote path)
        let (kid2, amt2, _) = EhashMeltPayment::parse_request_fields(
            "abc123",
            Some(r#"{"ehash_amount":10,"bolt11":"lnbc..."}"#),
        )
        .unwrap();
        assert_eq!(kid2, "abc123");
        assert_eq!(amt2, 10);
    }

    #[tokio::test]
    async fn test_melt_payment_creation() {
        let store = Arc::new(KeysetStore::new_in_memory());
        let manager = Arc::new(KeysetLifecycleManager::new(
            test_config(),
            store,
            crate::config::default_tranches(),
        ));
        let payment = EhashMeltPayment::new(manager);

        let settings = payment.get_settings().await.unwrap();
        assert_eq!(settings.unit, "ehash");
        assert!(settings.custom.contains_key("ehash"));
    }

    fn melt_opts(keyset_id: &str, ehash_amount: u64) -> OutgoingPaymentOptions {
        OutgoingPaymentOptions::Custom(Box::new(CustomOutgoingPaymentOptions {
            method: EHASH_PAYMENT_METHOD.to_string(),
            request: serde_json::json!({"keyset_id": keyset_id, "ehash_amount": ehash_amount})
                .to_string(),
            amount: None,
            max_fee_amount: None,
            timeout_secs: None,
            melt_options: None,
            extra_json: None,
            quote_id: cdk_common::QuoteId::new(),
        }))
    }

    async fn melting_store(
        keyset_id: &str,
        ratio: f64,
        available_sats: u64,
        total_ehash: u64,
        min_melt_sats: u64,
    ) -> Arc<KeysetStore> {
        let store = Arc::new(KeysetStore::new_in_memory());
        let mut lc = KeysetLifecycle::new_active(keyset_id.to_string(), 0);
        lc.transition_to_calculating_ln([1u8; 32], available_sats)
            .unwrap();
        lc.transition_to_melting(
            ratio,
            available_sats,
            total_ehash,
            min_melt_sats,
            vec![],
            100,
        )
        .unwrap();
        store.upsert(lc).await.unwrap();
        store
    }

    #[tokio::test]
    async fn test_min_melt_sats_enforcement() {
        let keyset_id = "ks_min_melt";
        // ratio=0.001, min=1000: need 1_000_000 ehash for exactly 1000 sats
        let store = melting_store(keyset_id, 0.001, 2_000_000, 1_000_000_000, 1000).await;
        let manager = Arc::new(KeysetLifecycleManager::new(
            test_config(),
            store,
            crate::config::default_tranches(),
        ));
        let payment = EhashMeltPayment::new(manager);
        let unit = tranche_unit(0);

        // 500 ehash × 0.001 = 0.5 → 0 sats, below 1000 minimum
        let result = payment
            .get_payment_quote(&unit, melt_opts(keyset_id, 500))
            .await;
        assert!(
            matches!(&result, Err(PaymentError::Custom(msg)) if msg.contains("below minimum")),
            "Expected 'below minimum' error, got: {:?}",
            result
        );

        // 1_000_000 ehash × 0.001 = 1000 sats, exactly at minimum — passes this check
        let result_at_min = payment
            .get_payment_quote(&unit, melt_opts(keyset_id, 1_000_000))
            .await;
        if let Err(PaymentError::Custom(msg)) = &result_at_min {
            assert!(
                !msg.contains("below minimum"),
                "At-minimum amount should not fail min check, got: {}",
                msg
            );
        }
    }

    #[tokio::test]
    async fn test_zero_ehash_ratio_melt_fails() {
        let keyset_id = "ks_zero_ratio";
        // ratio=0.0 because no shares were mined before the block was found
        let store = melting_store(keyset_id, 0.0, 100_000, 0, 1000).await;
        let manager = Arc::new(KeysetLifecycleManager::new(
            test_config(),
            store,
            crate::config::default_tranches(),
        ));
        let payment = EhashMeltPayment::new(manager);
        let unit = tranche_unit(0);

        // Any amount × 0.0 = 0 sats → below min_melt_sats=1000
        let result = payment
            .get_payment_quote(&unit, melt_opts(keyset_id, 1_000_000))
            .await;
        assert!(
            matches!(&result, Err(PaymentError::Custom(msg)) if msg.contains("below minimum")),
            "Expected 'below minimum' for zero-ratio keyset, got: {:?}",
            result
        );
    }

    // -----------------------------------------------------------------------
    // Scripted LN backend and fixtures
    // -----------------------------------------------------------------------

    /// What a scripted LN call returns. `Err` is an indeterminate send error.
    #[derive(Debug, Clone, Copy)]
    enum Scripted {
        Status(MeltQuoteState),
        Err,
    }

    /// LN backend whose make_payment and check_outgoing_payment results are
    /// scripted by the test.
    #[derive(Default)]
    struct MockLn {
        pay_results: std::sync::Mutex<std::collections::VecDeque<Scripted>>,
        /// None: the payment is unknown to the node (PaymentNotFound).
        check_result: std::sync::Mutex<Option<Scripted>>,
        pay_calls: std::sync::atomic::AtomicUsize,
    }

    const PREIMAGE: &str = "00112233";

    impl MockLn {
        fn new(pay: Scripted) -> Arc<Self> {
            let ln = Arc::new(Self::default());
            ln.pay_results.lock().unwrap().push_back(pay);
            ln
        }

        fn set_check(&self, check: Option<Scripted>) {
            *self.check_result.lock().unwrap() = check;
        }

        fn pay_calls(&self) -> usize {
            self.pay_calls.load(std::sync::atomic::Ordering::SeqCst)
        }

        fn reply(
            id: PaymentIdentifier,
            scripted: Option<Scripted>,
        ) -> Result<MakePaymentResponse, PaymentError> {
            match scripted {
                Some(Scripted::Status(status)) => Ok(MakePaymentResponse {
                    payment_lookup_id: id,
                    payment_proof: (status == MeltQuoteState::Paid).then(|| PREIMAGE.to_string()),
                    status,
                    total_spent: Amount::new(0, CurrencyUnit::Sat),
                }),
                Some(Scripted::Err) => Err(PaymentError::Custom("persistence failed".to_string())),
                None => Err(PaymentError::Custom("payment not found".to_string())),
            }
        }
    }

    #[async_trait]
    impl MintPayment for MockLn {
        type Err = PaymentError;

        async fn get_settings(&self) -> Result<SettingsResponse, Self::Err> {
            unimplemented!()
        }

        async fn create_incoming_payment_request(
            &self,
            _options: IncomingPaymentOptions,
        ) -> Result<CreateIncomingPaymentResponse, Self::Err> {
            unimplemented!()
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
            self.pay_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let OutgoingPaymentOptions::Bolt11(opts) = options else {
                panic!("MockLn only pays bolt11");
            };
            let id = PaymentIdentifier::PaymentHash(*opts.bolt11.payment_hash().as_ref());
            let next = self.pay_results.lock().unwrap().pop_front();
            Self::reply(id, Some(next.expect("unscripted make_payment call")))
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
            assert!(matches!(
                payment_identifier,
                PaymentIdentifier::PaymentHash(_)
            ));
            let check = *self.check_result.lock().unwrap();
            Self::reply(payment_identifier.clone(), check)
        }
    }

    /// A signed regtest invoice for `sats`; `seed` makes the payment hash unique.
    fn invoice(sats: u64, seed: u8) -> String {
        use bitcoin::hashes::{sha256, Hash};
        use bitcoin::secp256k1::{Secp256k1, SecretKey};
        use cdk_common::lightning_invoice::{Currency, InvoiceBuilder, PaymentSecret};

        let key = SecretKey::from_slice(&[0x42; 32]).unwrap();
        InvoiceBuilder::new(Currency::Regtest)
            .description("ehash melt test".to_string())
            .payment_hash(sha256::Hash::hash(&[seed]))
            .payment_secret(PaymentSecret([7u8; 32]))
            .amount_milli_satoshis(sats * 1000)
            .current_timestamp()
            .min_final_cltv_expiry_delta(144)
            .build_signed(|hash| Secp256k1::new().sign_ecdsa_recoverable(hash, &key))
            .unwrap()
            .to_string()
    }

    fn bolt11_melt_opts(
        quote_id: &cdk_common::QuoteId,
        keyset_id: &str,
        ehash_amount: u64,
        bolt11: Option<&str>,
    ) -> OutgoingPaymentOptions {
        let mut request = serde_json::json!({"keyset_id": keyset_id, "ehash_amount": ehash_amount});
        if let Some(b) = bolt11 {
            request["bolt11"] = serde_json::Value::String(b.to_string());
        }
        OutgoingPaymentOptions::Custom(Box::new(CustomOutgoingPaymentOptions {
            method: EHASH_PAYMENT_METHOD.to_string(),
            request: request.to_string(),
            amount: None,
            max_fee_amount: None,
            timeout_secs: None,
            melt_options: None,
            extra_json: None,
            quote_id: quote_id.clone(),
        }))
    }

    /// Melt inputs that are always the given `(keyset id, amount)` proofs.
    struct StubInputs(Vec<(String, u64)>);

    #[async_trait]
    impl MeltInputs for StubInputs {
        async fn input_proofs(
            &self,
            _quote_id: &cdk_common::QuoteId,
        ) -> Result<Vec<(String, u64)>, String> {
            Ok(self.0.clone())
        }
    }

    /// ratio 0.001, 1_000_000 sats available, min 1000 sats.
    const KS: &str = "ks_melt";
    const EHASH: u64 = 2_000_000;
    const SATS: u64 = 2000;
    const AVAILABLE: u64 = 1_000_000;

    struct Fixture {
        store: Arc<KeysetStore>,
        payment: EhashMeltPayment,
    }

    impl Fixture {
        async fn new(ln: Option<Arc<MockLn>>) -> Self {
            let store = melting_store(KS, 0.001, AVAILABLE, 1_000_000_000, 1000).await;
            let manager = Arc::new(KeysetLifecycleManager::new(
                test_config(),
                store.clone(),
                crate::config::default_tranches(),
            ));
            let payment = EhashMeltPayment::new(manager);
            payment
                .set_melt_inputs(Arc::new(StubInputs(vec![(KS.to_string(), EHASH)])))
                .await;
            if let Some(ln) = ln {
                payment.set_ln_backend(ln).await;
            }
            Self { store, payment }
        }

        async fn remaining(&self) -> u64 {
            self.store
                .get(&KS.to_string())
                .await
                .unwrap()
                .remaining_sats()
                .unwrap()
        }

        async fn melt(&self, q: &cdk_common::QuoteId, bolt11: Option<&str>) -> MakePaymentResponse {
            self.payment
                .make_payment(&tranche_unit(0), bolt11_melt_opts(q, KS, EHASH, bolt11))
                .await
                .expect("make_payment must not error once the request parses")
        }

        async fn check(&self, q: &cdk_common::QuoteId) -> MakePaymentResponse {
            self.payment
                .check_outgoing_payment(&PaymentIdentifier::QuoteId(q.clone()))
                .await
                .unwrap()
        }

        async fn record_state(&self, q: &cdk_common::QuoteId) -> MeltRedemptionState {
            self.store
                .get_melt_redemption(&q.to_string())
                .await
                .unwrap()
                .unwrap()
                .state
        }
    }

    // -----------------------------------------------------------------------
    // Melt outcome tests
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn test_quote_lookup_id_is_the_quote_id() {
        let fx = Fixture::new(None).await;
        let q = cdk_common::QuoteId::new();
        let quote = fx
            .payment
            .get_payment_quote(
                &tranche_unit(0),
                bolt11_melt_opts(&q, KS, EHASH, Some(&invoice(SATS, 1))),
            )
            .await
            .unwrap();
        assert_eq!(quote.request_lookup_id, Some(PaymentIdentifier::QuoteId(q)));
    }

    #[tokio::test]
    async fn check_outgoing_payment_never_paid_without_record() {
        let fx = Fixture::new(None).await;
        let resp = fx.check(&cdk_common::QuoteId::new()).await;
        assert_eq!(resp.status, MeltQuoteState::Failed);

        // Pre-ledger lookup ids used to come back Paid, burning the proofs.
        let legacy = fx
            .payment
            .check_outgoing_payment(&PaymentIdentifier::CustomId(format!("{KS}:{EHASH}")))
            .await
            .unwrap();
        assert_eq!(legacy.status, MeltQuoteState::Unknown);
    }

    #[tokio::test]
    async fn ln_ok_paid_settles() {
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Paid));
        let fx = Fixture::new(Some(ln.clone())).await;
        let q = cdk_common::QuoteId::new();

        let resp = fx.melt(&q, Some(&invoice(SATS, 1))).await;
        assert_eq!(resp.status, MeltQuoteState::Paid);
        assert_eq!(resp.total_spent, Amount::new(EHASH, tranche_unit(0)));
        assert_eq!(
            resp.payment_lookup_id,
            PaymentIdentifier::QuoteId(q.clone())
        );
        assert_eq!(fx.remaining().await, AVAILABLE - SATS);
        assert_eq!(fx.record_state(&q).await, MeltRedemptionState::Paid);

        let check = fx.check(&q).await;
        assert_eq!(check.status, MeltQuoteState::Paid);
        assert_eq!(check.payment_proof.as_deref(), Some(PREIMAGE));
    }

    #[tokio::test]
    async fn ln_ok_failed_rolls_back() {
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Failed));
        let fx = Fixture::new(Some(ln)).await;
        let q = cdk_common::QuoteId::new();

        let resp = fx.melt(&q, Some(&invoice(SATS, 1))).await;
        assert_eq!(resp.status, MeltQuoteState::Failed);
        assert_eq!(
            resp.payment_lookup_id,
            PaymentIdentifier::QuoteId(q.clone())
        );
        assert_eq!(
            fx.remaining().await,
            AVAILABLE,
            "failed payout must release liquidity"
        );
        assert_eq!(fx.record_state(&q).await, MeltRedemptionState::Failed);
        assert_eq!(fx.check(&q).await.status, MeltQuoteState::Failed);
    }

    #[tokio::test]
    async fn ln_err_is_ambiguous_not_rolled_back() {
        let ln = MockLn::new(Scripted::Err);
        let fx = Fixture::new(Some(ln.clone())).await;
        let q = cdk_common::QuoteId::new();

        let resp = fx.melt(&q, Some(&invoice(SATS, 1))).await;
        assert_eq!(resp.status, MeltQuoteState::Unknown);
        assert_eq!(
            fx.remaining().await,
            AVAILABLE - SATS,
            "reservation must stay held"
        );
        assert_eq!(fx.record_state(&q).await, MeltRedemptionState::Dispatching);

        // The node has no record of the payment: still unknown, never Failed.
        ln.set_check(None);
        assert_eq!(fx.check(&q).await.status, MeltQuoteState::Unknown);
        assert_eq!(fx.remaining().await, AVAILABLE - SATS);

        // Once the node says it failed, the reservation is released exactly once.
        ln.set_check(Some(Scripted::Status(MeltQuoteState::Failed)));
        assert_eq!(fx.check(&q).await.status, MeltQuoteState::Failed);
        assert_eq!(fx.remaining().await, AVAILABLE);
        assert_eq!(fx.check(&q).await.status, MeltQuoteState::Failed);
        assert_eq!(fx.remaining().await, AVAILABLE);
    }

    #[tokio::test]
    async fn ln_pending_then_paid() {
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Pending));
        let fx = Fixture::new(Some(ln.clone())).await;
        let q = cdk_common::QuoteId::new();

        let resp = fx.melt(&q, Some(&invoice(SATS, 1))).await;
        assert_eq!(resp.status, MeltQuoteState::Pending);
        assert_eq!(fx.record_state(&q).await, MeltRedemptionState::Pending);

        ln.set_check(Some(Scripted::Status(MeltQuoteState::Pending)));
        assert_eq!(fx.check(&q).await.status, MeltQuoteState::Pending);

        ln.set_check(Some(Scripted::Status(MeltQuoteState::Paid)));
        let check = fx.check(&q).await;
        assert_eq!(check.status, MeltQuoteState::Paid);
        assert_eq!(check.total_spent, Amount::new(EHASH, tranche_unit(0)));
        assert_eq!(check.payment_proof.as_deref(), Some(PREIMAGE));
        assert_eq!(fx.remaining().await, AVAILABLE - SATS);
        assert_eq!(fx.record_state(&q).await, MeltRedemptionState::Paid);
    }

    #[tokio::test]
    async fn ln_ok_unknown_keeps_reservation() {
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Unknown));
        let fx = Fixture::new(Some(ln.clone())).await;
        let q = cdk_common::QuoteId::new();

        assert_eq!(
            fx.melt(&q, Some(&invoice(SATS, 1))).await.status,
            MeltQuoteState::Unknown
        );
        assert_eq!(fx.remaining().await, AVAILABLE - SATS);
        ln.set_check(Some(Scripted::Err));
        assert_eq!(fx.check(&q).await.status, MeltQuoteState::Unknown);
    }

    #[tokio::test]
    async fn pre_dispatch_failures_return_failed() {
        async fn assert_failed(
            fx: &Fixture,
            opts: OutgoingPaymentOptions,
            q: &cdk_common::QuoteId,
            what: &str,
        ) {
            let resp = fx
                .payment
                .make_payment(&tranche_unit(0), opts)
                .await
                .unwrap();
            assert_eq!(resp.status, MeltQuoteState::Failed, "{what}");
            assert_eq!(resp.total_spent, Amount::new(0, tranche_unit(0)), "{what}");
            assert_eq!(
                fx.remaining().await,
                AVAILABLE,
                "{what}: liquidity must not move"
            );
            assert_eq!(fx.check(q).await.status, MeltQuoteState::Failed, "{what}");
        }

        let ln = Arc::new(MockLn::default());
        let fx = Fixture::new(Some(ln.clone())).await;
        let q = cdk_common::QuoteId::new();

        // No bolt11: used to "succeed" while paying nobody.
        assert_failed(&fx, bolt11_melt_opts(&q, KS, EHASH, None), &q, "no bolt11").await;
        let q = cdk_common::QuoteId::new();
        assert_failed(
            &fx,
            bolt11_melt_opts(&q, KS, EHASH, Some(&invoice(SATS + 1, 1))),
            &q,
            "amount mismatch",
        )
        .await;
        let q = cdk_common::QuoteId::new();
        assert_failed(
            &fx,
            bolt11_melt_opts(&q, KS, EHASH, Some("lnbcrt-garbage")),
            &q,
            "invalid bolt11",
        )
        .await;
        let q = cdk_common::QuoteId::new();
        let too_much = (AVAILABLE + 1) * 1000;
        assert_failed(
            &fx,
            bolt11_melt_opts(&q, KS, too_much, Some(&invoice(AVAILABLE + 1, 1))),
            &q,
            "insufficient liquidity",
        )
        .await;
        let q = cdk_common::QuoteId::new();
        assert_failed(
            &fx,
            bolt11_melt_opts(&q, "ks_unknown", EHASH, Some(&invoice(SATS, 1))),
            &q,
            "not melting",
        )
        .await;

        // entered_at_height 100 + 144 expiry blocks: height 300 is past the window.
        fx.store
            .record_chain_tip(300, [9u8; 32], None, true)
            .await
            .unwrap();
        let q = cdk_common::QuoteId::new();
        assert_failed(
            &fx,
            bolt11_melt_opts(&q, KS, EHASH, Some(&invoice(SATS, 1))),
            &q,
            "expired",
        )
        .await;
        assert_eq!(ln.pay_calls(), 0, "nothing may be dispatched");

        let fx = Fixture::new(None).await;
        let q = cdk_common::QuoteId::new();
        assert_failed(
            &fx,
            bolt11_melt_opts(&q, KS, EHASH, Some(&invoice(SATS, 1))),
            &q,
            "no LN backend",
        )
        .await;
    }

    #[tokio::test]
    async fn make_payment_is_idempotent_per_quote() {
        // Dispatching (send errored): a repeat must reconcile, not pay again.
        let ln = MockLn::new(Scripted::Err);
        let fx = Fixture::new(Some(ln.clone())).await;
        let q = cdk_common::QuoteId::new();
        let bolt11 = invoice(SATS, 1);
        assert_eq!(
            fx.melt(&q, Some(&bolt11)).await.status,
            MeltQuoteState::Unknown
        );
        ln.set_check(Some(Scripted::Status(MeltQuoteState::Pending)));
        assert_eq!(
            fx.melt(&q, Some(&bolt11)).await.status,
            MeltQuoteState::Pending
        );
        assert_eq!(ln.pay_calls(), 1);
        assert_eq!(fx.remaining().await, AVAILABLE - SATS, "reserved once");

        // Paid: a repeat reports the stored result.
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Paid));
        let fx = Fixture::new(Some(ln.clone())).await;
        let q = cdk_common::QuoteId::new();
        assert_eq!(
            fx.melt(&q, Some(&bolt11)).await.status,
            MeltQuoteState::Paid
        );
        let again = fx.melt(&q, Some(&bolt11)).await;
        assert_eq!(again.status, MeltQuoteState::Paid);
        assert_eq!(again.payment_proof.as_deref(), Some(PREIMAGE));
        assert_eq!(ln.pay_calls(), 1);
        assert_eq!(fx.remaining().await, AVAILABLE - SATS);
    }

    #[tokio::test]
    async fn melt_in_another_unit_is_refused() {
        // KS is in unit ehash-t0 (the lifecycle default). A quote or a
        // payment in any other ehash unit must not debit it.
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Paid));
        let fx = Fixture::new(Some(ln.clone())).await;
        let bolt11 = invoice(SATS, 1);
        for unit in [tranche_unit(1), legacy_unit()] {
            let quote = fx
                .payment
                .get_payment_quote(&unit, melt_opts(KS, EHASH))
                .await;
            assert!(
                matches!(&quote, Err(PaymentError::Custom(m)) if m.contains("not the quote unit")),
                "{unit}: {quote:?}"
            );

            let q = cdk_common::QuoteId::new();
            let paid = fx
                .payment
                .make_payment(&unit, bolt11_melt_opts(&q, KS, EHASH, Some(&bolt11)))
                .await;
            assert!(
                !matches!(&paid, Ok(r) if r.status == MeltQuoteState::Paid),
                "{unit}: {paid:?}"
            );
        }
        assert_eq!(ln.pay_calls(), 0);
        assert_eq!(fx.remaining().await, AVAILABLE);

        let quote = fx
            .payment
            .get_payment_quote(&tranche_unit(0), melt_opts(KS, EHASH))
            .await;
        assert!(quote.is_ok(), "{quote:?}");
    }

    #[tokio::test]
    async fn failed_quote_can_be_retried() {
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Failed));
        ln.pay_results
            .lock()
            .unwrap()
            .push_back(Scripted::Status(MeltQuoteState::Paid));
        let fx = Fixture::new(Some(ln.clone())).await;
        let q = cdk_common::QuoteId::new();
        let bolt11 = invoice(SATS, 1);

        assert_eq!(
            fx.melt(&q, Some(&bolt11)).await.status,
            MeltQuoteState::Failed
        );
        assert_eq!(fx.remaining().await, AVAILABLE);
        assert_eq!(
            fx.melt(&q, Some(&bolt11)).await.status,
            MeltQuoteState::Paid
        );
        assert_eq!(ln.pay_calls(), 2);
        assert_eq!(fx.remaining().await, AVAILABLE - SATS);
    }

    #[tokio::test]
    async fn duplicate_payment_hash_rejected() {
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Pending));
        let fx = Fixture::new(Some(ln.clone())).await;
        let bolt11 = invoice(SATS, 1);

        let q1 = cdk_common::QuoteId::new();
        assert_eq!(
            fx.melt(&q1, Some(&bolt11)).await.status,
            MeltQuoteState::Pending
        );
        let q2 = cdk_common::QuoteId::new();
        assert_eq!(
            fx.melt(&q2, Some(&bolt11)).await.status,
            MeltQuoteState::Failed
        );
        assert_eq!(ln.pay_calls(), 1, "the second quote must not be dispatched");
        assert_eq!(
            fx.remaining().await,
            AVAILABLE - SATS,
            "only the first quote reserves"
        );
        assert_eq!(fx.check(&q2).await.status, MeltQuoteState::Failed);
    }

    #[tokio::test]
    async fn check_with_no_ln_backend_is_unknown() {
        let fx = Fixture::new(None).await;
        let q = cdk_common::QuoteId::new();
        let hash = [5u8; 32];
        let outcome = fx
            .store
            .reserve_melt(&q.to_string(), &KS.to_string(), EHASH, SATS, &hash)
            .await
            .unwrap();
        assert_eq!(outcome, MeltReserveOutcome::Reserved);
        assert!(fx
            .store
            .mark_melt_dispatching(&q.to_string())
            .await
            .unwrap());

        assert_eq!(fx.check(&q).await.status, MeltQuoteState::Unknown);
        assert_eq!(fx.remaining().await, AVAILABLE - SATS);
    }

    #[tokio::test]
    async fn crashed_before_dispatch_compensates() {
        let fx = Fixture::new(Some(Arc::new(MockLn::default()))).await;
        let q = cdk_common::QuoteId::new();
        fx.store
            .reserve_melt(&q.to_string(), &KS.to_string(), EHASH, SATS, &[6u8; 32])
            .await
            .unwrap();
        assert_eq!(fx.remaining().await, AVAILABLE - SATS);

        // Never marked dispatching: the LN backend was never called.
        assert_eq!(fx.check(&q).await.status, MeltQuoteState::Failed);
        assert_eq!(fx.remaining().await, AVAILABLE);
        assert_eq!(fx.record_state(&q).await, MeltRedemptionState::Failed);
    }

    // -----------------------------------------------------------------------
    // Full CDK melts: what happens to the wallet's proofs
    // -----------------------------------------------------------------------

    struct CdkFixture {
        mint: crate::mint::cdk_mint::EhashCdkMint,
        store: Arc<KeysetStore>,
        keyset_id: cdk_common::Id,
        dir: std::path::PathBuf,
    }

    impl CdkFixture {
        async fn new(ln: Arc<MockLn>) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "ehash-melt-cdk-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let config = crate::config::MintConfig {
                listen_host: "127.0.0.1".to_string(),
                listen_port: 0,
                name: "melt test".to_string(),
                description: "melt test".to_string(),
                base_reward: 1_000,
                block_bonus_multiplier: 100,
                quote_expiry_secs: 86400,
                mint_seed: None,
            };
            let mint =
                crate::mint::cdk_mint::EhashCdkMint::new(config, 1, dir.join("mint.db"), [3u8; 32])
                    .await
                    .unwrap();
            let keyset_id = mint
                .mint()
                .keysets()
                .keysets
                .iter()
                .find(|k| k.unit == tranche_unit(0) && k.active)
                .unwrap()
                .id;

            let store = melting_store(
                &keyset_id.to_string(),
                0.001,
                AVAILABLE,
                1_000_000_000,
                1000,
            )
            .await;
            let manager = Arc::new(KeysetLifecycleManager::new(
                test_config(),
                store.clone(),
                crate::config::default_tranches(),
            ));
            mint.melt_payment().set_keyset_manager(manager).await;
            mint.melt_payment().set_ln_backend(ln).await;
            Self {
                mint,
                store,
                keyset_id,
                dir,
            }
        }

        /// Proofs worth `EHASH` signed by the melting keyset.
        async fn proofs(&self) -> cdk_common::Proofs {
            self.proofs_worth(EHASH).await
        }

        /// Proofs worth `amount` signed by the melting keyset.
        async fn proofs_worth(&self, amount: u64) -> cdk_common::Proofs {
            let amounts: Vec<u64> = (0..32).map(|i| 1u64 << i).collect();
            let premint = cdk_common::PreMintSecrets::random(
                self.keyset_id,
                cdk_common::Amount::from(amount),
                &cdk_common::amount::SplitTarget::default(),
                &(0, amounts).into(),
            )
            .unwrap();
            let sigs = self
                .mint
                .mint()
                .blind_sign(premint.blinded_messages())
                .await
                .unwrap();
            let keys = self
                .mint
                .mint()
                .keyset_pubkeys(&self.keyset_id)
                .unwrap()
                .keysets[0]
                .keys
                .clone();
            cdk_common::dhke::construct_proofs(sigs, premint.rs(), premint.secrets(), &keys)
                .unwrap()
        }

        async fn melt(
            &self,
            proofs: &cdk_common::Proofs,
        ) -> (cdk_common::QuoteId, Result<(), cdk::Error>) {
            self.melt_claiming(&self.keyset_id.to_string(), proofs)
                .await
        }

        /// Melt `proofs` with a request that debits `keyset_id`'s payout.
        async fn melt_claiming(
            &self,
            keyset_id: &str,
            proofs: &cdk_common::Proofs,
        ) -> (cdk_common::QuoteId, Result<(), cdk::Error>) {
            self.melt_with_change(keyset_id, proofs, None).await
        }

        /// Melt `proofs` for an `EHASH` quote, offering NUT-08 change `outputs`.
        async fn melt_with_change(
            &self,
            keyset_id: &str,
            proofs: &cdk_common::Proofs,
            outputs: Option<Vec<cdk_common::BlindedMessage>>,
        ) -> (cdk_common::QuoteId, Result<(), cdk::Error>) {
            let request = serde_json::json!({
                "keyset_id": keyset_id,
                "ehash_amount": EHASH,
                "bolt11": invoice(SATS, 1),
            });
            let quote = self
                .mint
                .mint()
                .get_melt_quote(cdk::MeltQuoteRequest::Custom(
                    cdk_common::nut05::MeltQuoteCustomRequest {
                        method: EHASH_PAYMENT_METHOD.to_string(),
                        request: request.to_string(),
                        unit: tranche_unit(0),
                        amount: None,
                        extra: serde_json::Value::Null,
                    },
                ))
                .await
                .unwrap();
            let quote_id = quote.quote().unwrap().clone();
            let result = self
                .mint
                .mint()
                .melt(&cdk_common::MeltRequest::new(
                    quote_id.clone(),
                    proofs.clone(),
                    outputs,
                ))
                .await;
            let result = match result {
                Ok(pending) => pending.await.map(|_| ()),
                Err(e) => Err(e),
            };
            (quote_id, result)
        }

        async fn proof_states(&self, proofs: &cdk_common::Proofs) -> Vec<cdk_common::State> {
            use cdk_common::ProofsMethods;
            let ys = proofs.ys().unwrap();
            self.mint
                .mint()
                .check_state(&cdk_common::CheckStateRequest { ys })
                .await
                .unwrap()
                .states
                .into_iter()
                .map(|s| s.state)
                .collect()
        }

        async fn remaining(&self) -> u64 {
            self.store
                .get(&self.keyset_id.to_string())
                .await
                .unwrap()
                .remaining_sats()
                .unwrap()
        }
    }

    impl Drop for CdkFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn all(states: &[cdk_common::State], want: cdk_common::State) -> bool {
        !states.is_empty() && states.iter().all(|s| *s == want)
    }

    #[tokio::test]
    async fn cdk_melt_ln_error_then_failed_returns_proofs() {
        // Before the redemption ledger, an LN error here burned the proofs:
        // CDK re-checked the quote and the processor answered Paid.
        let ln = MockLn::new(Scripted::Err);
        ln.set_check(Some(Scripted::Status(MeltQuoteState::Failed)));
        let fx = CdkFixture::new(ln.clone()).await;
        let proofs = fx.proofs().await;

        let (_, result) = fx.melt(&proofs).await;
        assert!(result.is_err(), "failed payout must not report success");
        assert!(all(
            &fx.proof_states(&proofs).await,
            cdk_common::State::Unspent
        ));
        assert_eq!(fx.remaining().await, AVAILABLE);
    }

    #[tokio::test]
    async fn cdk_melt_unknown_outcome_stays_pending_until_resolved() {
        let ln = MockLn::new(Scripted::Err);
        let fx = CdkFixture::new(ln.clone()).await;
        let proofs = fx.proofs().await;

        // Node has no record: the melt must stay pending, proofs reserved.
        let (quote_id, _) = fx.melt(&proofs).await;
        assert!(all(
            &fx.proof_states(&proofs).await,
            cdk_common::State::Pending
        ));
        let polled = fx.mint.mint().check_melt_quote(&quote_id).await.unwrap();
        assert_eq!(polled.state(), MeltQuoteState::Pending);
        assert!(all(
            &fx.proof_states(&proofs).await,
            cdk_common::State::Pending
        ));
        assert_eq!(fx.remaining().await, AVAILABLE - SATS);

        // The node reports failure: the next poll returns the proofs.
        ln.set_check(Some(Scripted::Status(MeltQuoteState::Failed)));
        let polled = fx.mint.mint().check_melt_quote(&quote_id).await.unwrap();
        assert_eq!(polled.state(), MeltQuoteState::Unpaid);
        assert!(all(
            &fx.proof_states(&proofs).await,
            cdk_common::State::Unspent
        ));
        assert_eq!(fx.remaining().await, AVAILABLE);
    }

    #[tokio::test]
    async fn cdk_melt_pending_then_paid_spends_proofs() {
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Pending));
        ln.set_check(Some(Scripted::Status(MeltQuoteState::Pending)));
        let fx = CdkFixture::new(ln.clone()).await;
        let proofs = fx.proofs().await;

        let (quote_id, _) = fx.melt(&proofs).await;
        assert!(all(
            &fx.proof_states(&proofs).await,
            cdk_common::State::Pending
        ));

        ln.set_check(Some(Scripted::Status(MeltQuoteState::Paid)));
        let polled = fx.mint.mint().check_melt_quote(&quote_id).await.unwrap();
        assert_eq!(polled.state(), MeltQuoteState::Paid);
        assert!(all(
            &fx.proof_states(&proofs).await,
            cdk_common::State::Spent
        ));
        assert_eq!(fx.remaining().await, AVAILABLE - SATS);
    }

    #[tokio::test]
    async fn cdk_melt_refuses_inputs_from_another_keyset() {
        // The request names the keyset whose payout is debited. Proofs on the
        // melting keyset must not be able to claim a richer keyset's slice.
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Paid));
        let fx = CdkFixture::new(ln.clone()).await;
        let rich = "00ffffffffffffff";
        let mut lc = KeysetLifecycle::new_active(rich.to_string(), 0);
        lc.transition_to_calculating_ln([2u8; 32], AVAILABLE)
            .unwrap();
        lc.transition_to_melting(0.001, AVAILABLE, 1_000_000_000, 1000, vec![], 100)
            .unwrap();
        fx.store.upsert(lc).await.unwrap();
        let proofs = fx.proofs().await;

        let (_, result) = fx.melt_claiming(rich, &proofs).await;
        assert!(result.is_err(), "melt across keysets must fail");
        assert_eq!(ln.pay_calls(), 0, "nothing may be paid");
        assert!(all(
            &fx.proof_states(&proofs).await,
            cdk_common::State::Unspent
        ));
        let rich_remaining = fx
            .store
            .get(&rich.to_string())
            .await
            .unwrap()
            .remaining_sats()
            .unwrap();
        assert_eq!(rich_remaining, AVAILABLE);
        assert_eq!(fx.remaining().await, AVAILABLE);

        // The same proofs still melt against their own keyset.
        let (_, result) = fx.melt(&proofs).await;
        assert!(result.is_ok(), "own-keyset melt: {result:?}");
        assert_eq!(ln.pay_calls(), 1);
        assert_eq!(fx.remaining().await, AVAILABLE - SATS);
    }

    #[tokio::test]
    async fn cdk_melt_with_change_is_refused() {
        // Surplus inputs would be signed as change on the unit's Active
        // keyset: a Melting cohort's proofs would migrate into the next
        // cohort, dodging the swap guard. Melts must be exact.
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Paid));
        let fx = CdkFixture::new(ln.clone()).await;
        let proofs = fx.proofs_worth(EHASH + 1000).await;
        let change =
            cdk_common::PreMintSecrets::blank(fx.keyset_id, cdk_common::Amount::from(1000u64))
                .unwrap();
        let ks = fx.keyset_id.to_string();

        for outputs in [Some(change.blinded_messages()), None] {
            let with_change = outputs.is_some();
            let (_, result) = fx.melt_with_change(&ks, &proofs, outputs).await;
            assert!(result.is_err(), "change={with_change}: melt must fail");
            assert_eq!(ln.pay_calls(), 0, "nothing may be paid");
            assert!(all(
                &fx.proof_states(&proofs).await,
                cdk_common::State::Unspent
            ));
            assert_eq!(fx.remaining().await, AVAILABLE);
        }
    }

    #[tokio::test]
    async fn melt_without_input_lookup_is_refused() {
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Paid));
        let fx = Fixture::new(Some(ln.clone())).await;
        *fx.payment.melt_inputs.write().await = None;
        let q = cdk_common::QuoteId::new();
        let resp = fx.melt(&q, Some(&invoice(SATS, 1))).await;
        assert_eq!(resp.status, MeltQuoteState::Failed);
        assert_eq!(ln.pay_calls(), 0);
        assert_eq!(fx.remaining().await, AVAILABLE);

        // Inputs on another keyset are refused the same way.
        fx.payment
            .set_melt_inputs(Arc::new(StubInputs(vec![
                (KS.to_string(), EHASH - 1),
                ("other".to_string(), 1),
            ])))
            .await;
        let q = cdk_common::QuoteId::new();
        let resp = fx.melt(&q, Some(&invoice(SATS, 2))).await;
        assert_eq!(resp.status, MeltQuoteState::Failed);
        assert_eq!(ln.pay_calls(), 0);
        assert_eq!(fx.remaining().await, AVAILABLE);
    }

    #[tokio::test]
    async fn melt_inputs_must_match_the_quote_exactly() {
        let ln = MockLn::new(Scripted::Status(MeltQuoteState::Paid));
        let fx = Fixture::new(Some(ln.clone())).await;
        // Surplus would be signed as change on the Active keyset; a shortfall
        // is refused by CDK anyway but must not reach the LN backend either.
        for (seed, inputs) in [(1u8, EHASH + 1), (2, EHASH - 1), (3, u64::MAX)] {
            let mut proofs = vec![(KS.to_string(), inputs)];
            if inputs == u64::MAX {
                proofs.push((KS.to_string(), 1));
            }
            fx.payment
                .set_melt_inputs(Arc::new(StubInputs(proofs)))
                .await;
            let q = cdk_common::QuoteId::new();
            let resp = fx.melt(&q, Some(&invoice(SATS, seed))).await;
            assert_eq!(resp.status, MeltQuoteState::Failed, "inputs {inputs}");
        }
        assert_eq!(ln.pay_calls(), 0);
        assert_eq!(fx.remaining().await, AVAILABLE);
    }

    #[tokio::test]
    async fn cdk_melt_without_invoice_returns_proofs() {
        let ln = Arc::new(MockLn::default());
        let fx = CdkFixture::new(ln.clone()).await;
        let proofs = fx.proofs().await;
        let request = serde_json::json!({
            "keyset_id": fx.keyset_id.to_string(),
            "ehash_amount": EHASH,
        });
        let quote = fx
            .mint
            .mint()
            .get_melt_quote(cdk::MeltQuoteRequest::Custom(
                cdk_common::nut05::MeltQuoteCustomRequest {
                    method: EHASH_PAYMENT_METHOD.to_string(),
                    request: request.to_string(),
                    unit: tranche_unit(0),
                    amount: None,
                    extra: serde_json::Value::Null,
                },
            ))
            .await
            .unwrap();
        let quote_id = quote.quote().unwrap().clone();
        let result = match fx
            .mint
            .mint()
            .melt(&cdk_common::MeltRequest::new(
                quote_id,
                proofs.clone(),
                None,
            ))
            .await
        {
            Ok(pending) => pending.await.map(|_| ()),
            Err(e) => Err(e),
        };
        assert!(result.is_err());
        assert!(all(
            &fx.proof_states(&proofs).await,
            cdk_common::State::Unspent
        ));
        assert_eq!(ln.pay_calls(), 0);
        assert_eq!(fx.remaining().await, AVAILABLE);
    }
}
