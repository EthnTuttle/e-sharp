//! Signatory wrapper that enforces the ehash keyset lifecycle on inputs.
//!
//! CDK only knows a keyset's `active` flag and `final_expiry`. The ehash
//! lifecycle adds its own terminal state: once a cohort's melt window closes
//! the keyset is `Expired` and its proofs are worthless. [`CohortSignatory`]
//! wraps the real signatory and rejects such inputs on every path that
//! verifies proofs (swap, melt), so an Expired cohort cannot be swapped into
//! a live one.

use crate::keyset::KeysetStore;

use cdk_common::error::Error;
use cdk_common::{BlindSignature, BlindedMessage, Id, Proof};
use cdk_signatory::signatory::{RotateKeyArguments, Signatory, SignatoryKeySet, SignatoryKeysets};

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

/// Lifecycle view the signatory consults. The store is set once, after the
/// mint and the lifecycle manager are both built.
#[derive(Default)]
pub struct CohortGate {
    store: OnceLock<Arc<KeysetStore>>,
}

impl CohortGate {
    /// Attach the lifecycle store. Later calls are ignored.
    pub fn set_store(&self, store: Arc<KeysetStore>) {
        let _ = self.store.set(store);
    }

    /// Reject `proofs` if any of their keysets is lifecycle-Expired.
    ///
    /// Keysets without a lifecycle row (the legacy tombstone, or a mint
    /// running without a lifecycle store) are left to CDK's own checks.
    pub async fn check_inputs(&self, proofs: &[Proof]) -> Result<(), Error> {
        let Some(store) = self.store.get() else {
            return Ok(());
        };
        let ids: HashSet<String> = proofs.iter().map(|p| p.keyset_id.to_string()).collect();
        for id in ids {
            if let Some(lc) = store.get(&id).await {
                if lc.state.is_expired() {
                    return Err(Error::ExpiredKeyset);
                }
            }
        }
        Ok(())
    }

    /// [`check_swap_inputs`] against the attached store. With no store the
    /// guard is open, as there is no lifecycle to enforce.
    pub async fn check_swap_inputs<'a, I>(&self, keyset_ids: I) -> Result<(), SwapGuardError>
    where
        I: IntoIterator<Item = &'a Id>,
    {
        match self.store.get() {
            Some(store) => check_swap_inputs(store, keyset_ids).await,
            None => Ok(()),
        }
    }
}

/// Swap guard: every input keyset must be the lifecycle-Active keyset of
/// its unit.
///
/// A holder of a Calculating or Melting cohort must not swap into the active
/// cohort of the same unit, or they would dilute its miners at the next
/// payout. Such proofs can still be melted, or sent in exact denominations.
/// A keyset without a lifecycle row (the legacy tombstone) or in the legacy
/// unit is refused too.
pub async fn check_swap_inputs<'a, I>(
    store: &KeysetStore,
    keyset_ids: I,
) -> Result<(), SwapGuardError>
where
    I: IntoIterator<Item = &'a Id>,
{
    let ids: HashSet<&Id> = keyset_ids.into_iter().collect();
    for id in ids {
        let active = store
            .get(&id.to_string())
            .await
            .is_some_and(|lc| lc.state.is_active() && !lc.is_legacy_unit());
        if !active {
            return Err(SwapGuardError { keyset_id: *id });
        }
    }
    Ok(())
}

/// A swap input was not on its unit's Active keyset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwapGuardError {
    /// The first offending input keyset.
    pub keyset_id: Id,
}

impl SwapGuardError {
    /// NUT error code for the refusal (`KeysetInactive`).
    pub const CODE: u16 = 12002;
    /// Human readable reason sent to the wallet.
    pub const DETAIL: &'static str = "keyset inactive: melt or send exact";
}

impl SwapGuardError {
    /// NUT-00 error body: `{"code": 12002, "detail": ...}`.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "code": Self::CODE, "detail": Self::DETAIL })
    }
}

impl std::fmt::Display for SwapGuardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", Self::DETAIL, self.keyset_id)
    }
}

impl std::error::Error for SwapGuardError {}

/// [`Signatory`] that refuses lifecycle-Expired inputs and delegates the rest.
pub struct CohortSignatory {
    inner: Arc<dyn Signatory + Send + Sync>,
    gate: Arc<CohortGate>,
}

impl CohortSignatory {
    /// Wrap `inner`, consulting `gate` on every proof verification.
    pub fn new(inner: Arc<dyn Signatory + Send + Sync>, gate: Arc<CohortGate>) -> Self {
        Self { inner, gate }
    }
}

#[async_trait::async_trait]
impl Signatory for CohortSignatory {
    fn name(&self) -> String {
        self.inner.name()
    }

    async fn blind_sign(
        &self,
        blinded_messages: Vec<BlindedMessage>,
    ) -> Result<Vec<BlindSignature>, Error> {
        self.inner.blind_sign(blinded_messages).await
    }

    async fn verify_proofs(&self, proofs: Vec<Proof>) -> Result<(), Error> {
        self.gate.check_inputs(&proofs).await?;
        self.inner.verify_proofs(proofs).await
    }

    async fn keysets(&self) -> Result<SignatoryKeysets, Error> {
        self.inner.keysets().await
    }

    async fn subscribe_keysets(
        &self,
    ) -> Result<tokio::sync::watch::Receiver<SignatoryKeysets>, Error> {
        self.inner.subscribe_keysets().await
    }

    async fn rotate_keyset(&self, args: RotateKeyArguments) -> Result<SignatoryKeySet, Error> {
        self.inner.rotate_keyset(args).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyset::{KeysetLifecycle, LEGACY_UNIT};
    use std::str::FromStr;

    const ACTIVE: &str = "00a1b2c3d4e5f607";
    const CALCULATING: &str = "00b1b2c3d4e5f607";
    const MELTING: &str = "00c1b2c3d4e5f607";
    const LEGACY: &str = "00d1b2c3d4e5f607";
    const UNKNOWN: &str = "00e1b2c3d4e5f607";

    fn id(s: &str) -> Id {
        Id::from_str(s).unwrap()
    }

    async fn store() -> KeysetStore {
        let store = KeysetStore::new_in_memory();
        store
            .upsert(KeysetLifecycle::new_active(ACTIVE.to_string(), 0))
            .await
            .unwrap();

        let mut lc = KeysetLifecycle::new_active(CALCULATING.to_string(), 0);
        lc.transition_to_calculating_block([1; 32], [0; 32], 5)
            .unwrap();
        store.upsert(lc).await.unwrap();

        let mut lc = KeysetLifecycle::new_active(MELTING.to_string(), 0);
        lc.transition_to_calculating_ln([2; 32], 100).unwrap();
        lc.transition_to_melting(0.5, 50, 100, 1, vec![], 0)
            .unwrap();
        store.upsert(lc).await.unwrap();

        let mut lc = KeysetLifecycle::new_active(LEGACY.to_string(), 0);
        lc.unit = LEGACY_UNIT.to_string();
        store.upsert(lc).await.unwrap();
        store
    }

    #[tokio::test]
    async fn swap_guard_accepts_only_active_tranche_keysets() {
        let store = store().await;
        assert_eq!(
            check_swap_inputs(&store, &[id(ACTIVE), id(ACTIVE)]).await,
            Ok(())
        );
        for refused in [CALCULATING, MELTING, LEGACY, UNKNOWN] {
            let result = check_swap_inputs(&store, &[id(ACTIVE), id(refused)]).await;
            assert_eq!(
                result,
                Err(SwapGuardError {
                    keyset_id: id(refused)
                }),
                "{refused}"
            );
        }
        let body = SwapGuardError {
            keyset_id: id(MELTING),
        }
        .to_json();
        assert_eq!(body["code"], 12002);
        assert_eq!(body["detail"], "keyset inactive: melt or send exact");
    }

    #[tokio::test]
    async fn gate_without_store_is_open() {
        let gate = CohortGate::default();
        assert_eq!(gate.check_swap_inputs(&[id(UNKNOWN)]).await, Ok(()));
        gate.set_store(Arc::new(store().await));
        assert!(gate.check_swap_inputs(&[id(UNKNOWN)]).await.is_err());
    }
}
