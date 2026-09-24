//! Ehash melt payment processor.
//!
//! This module implements the CDK `MintPayment` trait for melting ehash tokens.
//! When a user wants to convert ehash tokens to sats, this processor:
//! 1. Validates the keyset is in Melting state
//! 2. Calculates the sat output using the keyset's ehash:sat ratio
//! 3. Delegates actual payment to an LN backend (or handles internally)
//! 4. Records the redemption in the keyset lifecycle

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

use crate::keyset::KeysetLifecycleManager;

use super::ehash_unit;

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
}

impl EhashMeltPayment {
    /// Create a new ehash melt payment processor with no keyset manager yet.
    /// Call `set_keyset_manager()` before any melt operations.
    pub fn new_uninit() -> Self {
        Self {
            keyset_manager: RwLock::new(None),
            ln_backend: RwLock::new(None),
        }
    }

    /// Create a new ehash melt payment processor.
    pub fn new(keyset_manager: Arc<KeysetLifecycleManager>) -> Self {
        Self {
            keyset_manager: RwLock::new(Some(keyset_manager)),
            ln_backend: RwLock::new(None),
        }
    }

    /// Wire up the keyset manager after CDK mint construction.
    pub async fn set_keyset_manager(&self, manager: Arc<KeysetLifecycleManager>) {
        *self.keyset_manager.write().await = Some(manager);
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
        let extra = extra_json
            .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
        let ehash_amount = extra.as_ref().and_then(|v| v.get("ehash_amount")?.as_u64())?;
        let bolt11 = extra.as_ref().and_then(|v| v.get("bolt11")?.as_str().map(String::from));
        Some((keyset_id, ehash_amount, bolt11))
    }

}

impl std::fmt::Debug for EhashMeltPayment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EhashMeltPayment")
            .field("has_ln_backend", &self.ln_backend.try_read().map(|g| g.is_some()).unwrap_or(false))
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
        if unit != &ehash_unit() {
            return Err(PaymentError::Custom(format!(
                "EhashMeltPayment only handles ehash unit, got {:?}",
                unit
            )));
        }

        let (keyset_id, ehash_amount, bolt11_request) = match options {
            OutgoingPaymentOptions::Custom(ref custom) => {
                Self::parse_request_fields(&custom.request, custom.extra_json.as_deref())
                    .ok_or_else(|| PaymentError::Custom(
                        "Missing keyset_id or ehash_amount in melt request".to_string()
                    ))?
            }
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
        let fee_sats = if let (Some(ref invoice_str), Some(ln)) =
            (bolt11_request.as_ref(), self.ln_backend.read().await.as_ref())
        {
            match invoice_str.parse::<cdk_common::Bolt11Invoice>() {
                Ok(bolt11) => {
                    let bolt11_opts = cdk_common::payment::Bolt11OutgoingPaymentOptions {
                        bolt11,
                        melt_options: None,
                        max_fee_amount: None,
                        timeout_secs: None,
                        quote_id: cdk_common::QuoteId::new(),
                    };
                    match ln.get_payment_quote(
                        &CurrencyUnit::Sat,
                        cdk_common::payment::OutgoingPaymentOptions::Bolt11(Box::new(bolt11_opts)),
                    ).await {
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
            request_lookup_id: Some(PaymentIdentifier::CustomId(format!("{}:{}", keyset_id, ehash_amount))),
            amount: Amount::new(ehash_amount, ehash_unit()),
            fee: Amount::new(0, ehash_unit()),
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
        // Validate this is an ehash unit request
        if unit != &ehash_unit() {
            return Err(PaymentError::Custom(format!(
                "EhashMeltPayment only handles ehash unit, got {:?}",
                unit
            )));
        }

        let (keyset_id, ehash_amount, bolt11_request) = match options {
            OutgoingPaymentOptions::Custom(ref custom) => {
                Self::parse_request_fields(&custom.request, custom.extra_json.as_deref())
                    .ok_or_else(|| PaymentError::Custom(
                        "Missing keyset_id or ehash_amount in melt request".to_string()
                    ))?
            }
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

        // Get keyset melt info (re-validate state)
        let melt_info = manager
            .get_melt_info(&keyset_id)
            .await
            .map_err(|e| PaymentError::Custom(format!("Failed to get melt info: {}", e)))?
            .ok_or_else(|| {
                PaymentError::Custom(format!("Keyset {} is not in Melting state", keyset_id))
            })?;

        // Calculate sat amount
        let sat_amount = (ehash_amount as f64 * melt_info.ehash_to_sat_ratio) as u64;

        // Re-validate all constraints
        if sat_amount < melt_info.min_melt_sats {
            return Err(PaymentError::Custom(format!(
                "Melt output {} sats below minimum {} sats",
                sat_amount, melt_info.min_melt_sats
            )));
        }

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

        // Drop manager guard before acquiring other locks
        drop(manager_guard);

        // If we have an LN backend and bolt11 request, reserve liquidity atomically
        // BEFORE making the LN payment to prevent the TOCTOU race condition.
        if let Some(bolt11_str) = bolt11_request {
            let ln_guard = self.ln_backend.read().await;
            if let Some(ln) = ln_guard.as_ref() {
                // Parse bolt11 invoice
                let bolt11: cdk_common::Bolt11Invoice = bolt11_str
                    .parse()
                    .map_err(|e| PaymentError::Custom(format!("Invalid bolt11 invoice: {}", e)))?;

                // Verify invoice amount matches expected sat_amount (or is amountless)
                if let Some(invoice_amount_msat) = bolt11.amount_milli_satoshis() {
                    let invoice_amount_sats = invoice_amount_msat / 1000;
                    if invoice_amount_sats != sat_amount {
                        return Err(PaymentError::Custom(format!(
                            "Invoice amount {} sats doesn't match expected {} sats",
                            invoice_amount_sats, sat_amount
                        )));
                    }
                }

                // Step 1: Atomically reserve liquidity BEFORE making the LN payment.
                // This prevents the TOCTOU race — if two concurrent melts both try to
                // reserve, only those that fit within remaining_sats will succeed.
                let reserved = self.keyset_manager
                    .read()
                    .await
                    .as_ref()
                    .ok_or_else(|| PaymentError::Custom("keyset manager not initialized".to_string()))?
                    .try_record_redemption(&keyset_id, ehash_amount, sat_amount)
                    .await
                    .map_err(|e| PaymentError::Custom(format!("Failed to reserve liquidity: {}", e)))?;

                if !reserved {
                    return Err(PaymentError::Custom(format!(
                        "Insufficient liquidity: melt of {} sats exceeds remaining balance",
                        sat_amount
                    )));
                }

                info!(
                    bolt11 = %bolt11_str,
                    sat_amount = sat_amount,
                    "Paying LN invoice for ehash melt (liquidity reserved)"
                );

                // Step 2: Make the LN payment with liquidity already reserved
                let bolt11_options = cdk_common::payment::Bolt11OutgoingPaymentOptions {
                    bolt11,
                    melt_options: None,
                    max_fee_amount: Some(Amount::new(sat_amount / 100, CurrencyUnit::Sat)),
                    timeout_secs: Some(60),
                    quote_id: cdk_common::QuoteId::new(),
                };

                let payment_options =
                    OutgoingPaymentOptions::Bolt11(Box::new(bolt11_options));

                let ln_response = match ln
                    .make_payment(&CurrencyUnit::Sat, payment_options)
                    .await
                {
                    Ok(resp) => resp,
                    Err(e) => {
                        // Step 3: LN payment failed — roll back the reservation
                        warn!(
                            keyset_id = %keyset_id,
                            sat_amount = sat_amount,
                            error = %e,
                            "LN payment failed, rolling back liquidity reservation"
                        );
                        if let Err(rollback_err) = self.keyset_manager
                            .read()
                            .await
                            .as_ref()
                            .ok_or_else(|| PaymentError::Custom("keyset manager not initialized".to_string()))
                            .unwrap()
                            .rollback_redemption(&keyset_id, ehash_amount, sat_amount)
                            .await
                        {
                            error!(
                                keyset_id = %keyset_id,
                                error = %rollback_err,
                                "CRITICAL: Failed to rollback liquidity reservation"
                            );
                        }
                        return Err(PaymentError::Custom(format!("LN payment failed: {}", e)));
                    }
                };

                info!(
                    keyset_id = %keyset_id,
                    ehash_amount = ehash_amount,
                    sat_amount = sat_amount,
                    status = ?ln_response.status,
                    payment_proof = ?ln_response.payment_proof,
                    "LN payment completed (liquidity was pre-reserved)"
                );

                // Return the LN payment response with ehash spent amount
                return Ok(MakePaymentResponse {
                    payment_lookup_id: ln_response.payment_lookup_id,
                    payment_proof: ln_response.payment_proof,
                    status: ln_response.status,
                    total_spent: Amount::new(ehash_amount, ehash_unit()),
                });
            } else {
                warn!(
                    bolt11 = %bolt11_str,
                    sat_amount = sat_amount,
                    "No LN backend configured - cannot process melt with invoice"
                );
                return Err(PaymentError::Custom(
                    "Lightning backend not available for melt payout".to_string(),
                ));
            }
        }

        // No bolt11 provided - this is a swap to ecash (internal melt)
        // Record redemption immediately since no external payment is needed
        self.keyset_manager
            .read()
            .await
            .as_ref()
            .ok_or_else(|| PaymentError::Custom("keyset manager not initialized".to_string()))?
            .record_redemption(&keyset_id, ehash_amount, sat_amount)
            .await
            .map_err(|e| PaymentError::Custom(format!("Failed to record redemption: {}", e)))?;

        info!(
            keyset_id = %keyset_id,
            ehash_amount = ehash_amount,
            sat_amount = sat_amount,
            "Internal melt (swap) recorded"
        );

        Ok(MakePaymentResponse {
            payment_lookup_id: PaymentIdentifier::CustomId(format!(
                "{}:{}",
                keyset_id, ehash_amount
            )),
            payment_proof: None,
            status: MeltQuoteState::Paid,
            total_spent: Amount::new(ehash_amount, ehash_unit()),
        })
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
        // For ehash, once recorded, payments are considered complete
        let id = match payment_identifier {
            PaymentIdentifier::CustomId(id) => id.clone(),
            _ => return Err(PaymentError::Custom("Invalid payment identifier".to_string())),
        };

        // Parse keyset_id and amount from the payment ID (format: "keyset_id:amount").
        // If the ID has no amount (just a keyset_id), the payment status is unknown —
        // return Unknown so CDK treats it as Failed and compensates the proofs.
        let parts: Vec<&str> = id.split(':').collect();
        if parts.len() != 2 {
            return Ok(MakePaymentResponse {
                payment_lookup_id: payment_identifier.clone(),
                payment_proof: None,
                status: MeltQuoteState::Unknown,
                total_spent: Amount::new(0, ehash_unit()),
            });
        }

        let ehash_amount: u64 = parts[1]
            .parse()
            .map_err(|_| PaymentError::Custom("Invalid amount in payment ID".to_string()))?;

        Ok(MakePaymentResponse {
            payment_lookup_id: payment_identifier.clone(),
            payment_proof: None,
            status: MeltQuoteState::Paid,
            total_spent: Amount::new(ehash_amount, ehash_unit()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyset::{KeysetLifecycleConfig, KeysetStore};
    use crate::keyset::state::KeysetLifecycle;
    use crate::mint::cdk_mint::EHASH_PAYMENT_METHOD;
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
        ).unwrap();
        assert_eq!(kid2, "abc123");
        assert_eq!(amt2, 10);
    }

    #[tokio::test]
    async fn test_melt_payment_creation() {
        let store = Arc::new(KeysetStore::new_in_memory());
        let manager = Arc::new(KeysetLifecycleManager::new(test_config(), store, crate::config::default_tranches()));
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
        lc.transition_to_calculating_ln([1u8; 32], available_sats).unwrap();
        lc.transition_to_melting(ratio, available_sats, total_ehash, min_melt_sats, vec![], 100)
            .unwrap();
        store.upsert(lc).await.unwrap();
        store
    }

    #[tokio::test]
    async fn test_min_melt_sats_enforcement() {
        let keyset_id = "ks_min_melt";
        // ratio=0.001, min=1000: need 1_000_000 ehash for exactly 1000 sats
        let store = melting_store(keyset_id, 0.001, 2_000_000, 1_000_000_000, 1000).await;
        let manager = Arc::new(KeysetLifecycleManager::new(test_config(), store, crate::config::default_tranches()));
        let payment = EhashMeltPayment::new(manager);
        let unit = ehash_unit();

        // 500 ehash × 0.001 = 0.5 → 0 sats, below 1000 minimum
        let result = payment.get_payment_quote(&unit, melt_opts(keyset_id, 500)).await;
        assert!(
            matches!(&result, Err(PaymentError::Custom(msg)) if msg.contains("below minimum")),
            "Expected 'below minimum' error, got: {:?}", result
        );

        // 1_000_000 ehash × 0.001 = 1000 sats, exactly at minimum — passes this check
        let result_at_min = payment.get_payment_quote(&unit, melt_opts(keyset_id, 1_000_000)).await;
        if let Err(PaymentError::Custom(msg)) = &result_at_min {
            assert!(
                !msg.contains("below minimum"),
                "At-minimum amount should not fail min check, got: {}", msg
            );
        }
    }

    #[tokio::test]
    async fn test_zero_ehash_ratio_melt_fails() {
        let keyset_id = "ks_zero_ratio";
        // ratio=0.0 because no shares were mined before the block was found
        let store = melting_store(keyset_id, 0.0, 100_000, 0, 1000).await;
        let manager = Arc::new(KeysetLifecycleManager::new(test_config(), store, crate::config::default_tranches()));
        let payment = EhashMeltPayment::new(manager);
        let unit = ehash_unit();

        // Any amount × 0.0 = 0 sats → below min_melt_sats=1000
        let result = payment.get_payment_quote(&unit, melt_opts(keyset_id, 1_000_000)).await;
        assert!(
            matches!(&result, Err(PaymentError::Custom(msg)) if msg.contains("below minimum")),
            "Expected 'below minimum' for zero-ratio keyset, got: {:?}", result
        );
    }

    #[tokio::test]
    async fn test_internal_melt_records_redemption() {
        let keyset_id = "ks_internal";
        let store = melting_store(keyset_id, 0.001, 1_000_000, 1_000_000_000, 1000).await;
        let manager = Arc::new(KeysetLifecycleManager::new(test_config(), store.clone(), crate::config::default_tranches()));
        let payment = EhashMeltPayment::new(manager);
        let unit = ehash_unit();

        // 2_000_000 ehash * 0.001 = 2000 sats (above min 1000)
        let result = payment.make_payment(&unit, melt_opts(keyset_id, 2_000_000)).await;
        assert!(result.is_ok(), "Internal melt should succeed: {:?}", result);

        let resp = result.unwrap();
        assert_eq!(resp.status, MeltQuoteState::Paid);
        assert_eq!(resp.total_spent, Amount::new(2_000_000, ehash_unit()));

        // Verify remaining_sats decreased
        let lc = store.get(&keyset_id.to_string()).await.unwrap();
        assert_eq!(lc.remaining_sats(), Some(998_000)); // 1_000_000 - 2000
    }
}
