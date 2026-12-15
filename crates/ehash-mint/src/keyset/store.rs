//! Persistence layer for keyset lifecycle state.
//!
//! Uses a separate `rusqlite` connection to the same SQLite file that CDK manages.
//! All ehash-specific tables are prefixed with `ehash_` to avoid collisions.
//!
//! Public methods are `async` to match the original API — internally the SQLite
//! calls are synchronous and fast (in-process, WAL mode).
//!
//! Schema overview:
//!   ehash_keysets              — one row per keyset (state discriminant + shared fields)
//!   ehash_keyset_calculating   — extra fields for Calculating state
//!   ehash_keyset_orphaned      — extra fields for Orphaned state
//!   ehash_keyset_melting       — extra fields for Melting state
//!   ehash_keyset_bucketed      — orphan keysets sharing a Melting payout (many-to-many)
//!   ehash_keyset_expired       — extra fields for Expired state
//!   ehash_orphan_bucket        — keysets detected orphaned, waiting to be bucketed
//!   ehash_chain_tips           — block height → prev_hash for orphan detection
//!   ehash_chain_epoch          — single row: last observed difficulty epoch (nBits)
//!   ehash_payout_carryover     — single row: payout sats no claimant could take yet
//!   ehash_meta                 — key/value metadata (one-shot migration flags)

use super::state::{KeysetId, KeysetLifecycle, KeysetState, PayoutTrigger};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tracing::{debug, info};

// ---------------------------------------------------------------------------
// KeysetStore
// ---------------------------------------------------------------------------

/// Store for keyset lifecycle state backed by SQLite.
#[derive(Debug)]
pub struct KeysetStore {
    conn: Mutex<Connection>,
}

impl KeysetStore {
    /// Open (or create) the store using the given SQLite database path.
    /// The connection runs in WAL mode and waits up to 5 s on lock contention.
    pub fn new(db_path: PathBuf) -> Result<Self, StoreError> {
        let conn = Connection::open(&db_path).map_err(StoreError::from_db)?;
        configure(&conn)?;
        create_tables(&conn)?;
        migrate(&conn)?;
        info!("Keyset store opened at {:?}", db_path);
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Create an in-memory store for testing.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn new_in_memory() -> Self {
        let conn = Connection::open_in_memory().expect("in-memory SQLite");
        configure(&conn).expect("configure in-memory db");
        create_tables(&conn).expect("create tables in in-memory db");
        Self {
            conn: Mutex::new(conn),
        }
    }

    // -----------------------------------------------------------------------
    // Read methods (async wrapper around sync internals)
    // -----------------------------------------------------------------------

    /// Fetch a single `KeysetLifecycle` by ID.
    pub async fn get(&self, keyset_id: &KeysetId) -> Option<KeysetLifecycle> {
        match self.get_sync(keyset_id) {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("store.get({keyset_id}): {e}");
                None
            }
        }
    }

    /// Fetch all keyset lifecycles.
    pub async fn get_all(&self) -> Vec<KeysetLifecycle> {
        self.get_by_state_str(None).unwrap_or_else(|e| {
            tracing::error!("store.get_all: {e}");
            vec![]
        })
    }

    /// Get the single active keyset (first found, for backward compat).
    pub async fn get_active(&self) -> Option<KeysetLifecycle> {
        match self.get_by_state_str(Some("active")) {
            Ok(mut v) => v.pop(),
            Err(e) => {
                tracing::error!("store.get_active: {e}");
                None
            }
        }
    }

    /// Get all active keysets (one per tranche in multi-tranche mode).
    pub async fn get_all_active(&self) -> Vec<KeysetLifecycle> {
        self.get_by_state_str(Some("active")).unwrap_or_else(|e| {
            tracing::error!("store.get_all_active: {e}");
            vec![]
        })
    }

    /// Get the active keyset for a specific tranche.
    pub async fn get_active_for_tranche(&self, tranche_index: usize) -> Option<KeysetLifecycle> {
        let actives = self.get_by_state_str(Some("active")).unwrap_or_else(|e| {
            tracing::error!("store.get_active_for_tranche: {e}");
            vec![]
        });
        actives
            .into_iter()
            .find(|lc| lc.tranche_index == tranche_index)
    }

    /// Get all keysets in Calculating state.
    pub async fn get_calculating(&self) -> Vec<KeysetLifecycle> {
        self.get_by_state_str(Some("calculating"))
            .unwrap_or_else(|e| {
                tracing::error!("store.get_calculating: {e}");
                vec![]
            })
    }

    /// Get all keysets in Melting state.
    pub async fn get_melting(&self) -> Vec<KeysetLifecycle> {
        self.get_by_state_str(Some("melting")).unwrap_or_else(|e| {
            tracing::error!("store.get_melting: {e}");
            vec![]
        })
    }

    // -----------------------------------------------------------------------
    // Write methods
    // -----------------------------------------------------------------------

    /// Insert or update a keyset lifecycle.
    pub async fn upsert(&self, lifecycle: KeysetLifecycle) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        write_lifecycle(&conn, &lifecycle, false)
    }

    /// Update a keyset lifecycle — errors if the keyset does not already exist.
    pub async fn update(&self, lifecycle: KeysetLifecycle) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        let exists: bool = conn
            .query_row(
                "SELECT 1 FROM ehash_keysets WHERE keyset_id = ?1",
                params![lifecycle.keyset_id],
                |_| Ok(true),
            )
            .optional()
            .map_err(StoreError::from_db)?
            .unwrap_or(false);

        if !exists {
            return Err(StoreError::NotFound(lifecycle.keyset_id));
        }
        write_lifecycle(&conn, &lifecycle, true)
    }

    /// Set the height and parent of a Calculating keyset's found block.
    ///
    /// Used once the mint's node can place the block: the found-block event
    /// often arrives before the node has it, so the keyset is first recorded
    /// with the height unknown. Only a row that is still Calculating on this
    /// exact block is touched, so a keyset that has already moved on (orphaned,
    /// melting) is never pulled back. Returns whether a row was updated.
    pub async fn set_block_found_position(
        &self,
        keyset_id: &KeysetId,
        block_hash: &[u8; 32],
        found_at_height: u64,
        prev_hash: &[u8; 32],
    ) -> Result<bool, StoreError> {
        let conn = self.conn.lock().unwrap();
        let rows = conn
            .execute(
                "UPDATE ehash_keyset_calculating
                 SET found_at_height = ?1, started_at_height = ?1, prev_hash = ?2
                 WHERE keyset_id = ?3
                   AND trigger_type = 'block_found'
                   AND block_hash = ?4
                   AND EXISTS (SELECT 1 FROM ehash_keysets k
                               WHERE k.keyset_id = ?3 AND k.state = 'calculating')",
                params![
                    found_at_height,
                    prev_hash.as_slice(),
                    keyset_id,
                    block_hash.as_slice()
                ],
            )
            .map_err(StoreError::from_db)?;
        Ok(rows > 0)
    }

    /// Increment `total_issued_ehash` for a keyset. Returns the new total.
    pub async fn record_issued(
        &self,
        keyset_id: &KeysetId,
        amount: u64,
    ) -> Result<u64, StoreError> {
        let conn = self.conn.lock().unwrap();
        let rows = conn
            .execute(
                "UPDATE ehash_keysets
                 SET total_issued_ehash = total_issued_ehash + ?1
                 WHERE keyset_id = ?2",
                params![amount, keyset_id],
            )
            .map_err(StoreError::from_db)?;

        if rows == 0 {
            return Err(StoreError::NotFound(keyset_id.clone()));
        }

        let total: u64 = conn
            .query_row(
                "SELECT total_issued_ehash FROM ehash_keysets WHERE keyset_id = ?1",
                params![keyset_id],
                |r| r.get(0),
            )
            .map_err(StoreError::from_db)?;

        Ok(total)
    }

    /// Increment `total_issued_ehash` for several keysets in one transaction.
    ///
    /// Duplicate keyset IDs are aggregated before writing, so a batch of shares
    /// in the same tranche costs one UPDATE + SELECT rather than one per share.
    /// Returns the new total for each keyset. If any keyset is missing, the
    /// whole batch is rolled back.
    pub async fn record_issued_batch(
        &self,
        increments: &[(KeysetId, u64)],
    ) -> Result<HashMap<KeysetId, u64>, StoreError> {
        if increments.is_empty() {
            return Ok(HashMap::new());
        }

        let mut aggregated: HashMap<KeysetId, u64> = HashMap::new();
        for (keyset_id, amount) in increments {
            *aggregated.entry(keyset_id.clone()).or_default() += amount;
        }

        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(StoreError::from_db)?;
        let mut totals = HashMap::with_capacity(aggregated.len());

        for (keyset_id, amount) in &aggregated {
            let rows = tx
                .execute(
                    "UPDATE ehash_keysets
                     SET total_issued_ehash = total_issued_ehash + ?1
                     WHERE keyset_id = ?2",
                    params![amount, keyset_id],
                )
                .map_err(StoreError::from_db)?;

            if rows == 0 {
                return Err(StoreError::NotFound(keyset_id.clone()));
            }

            let total: u64 = tx
                .query_row(
                    "SELECT total_issued_ehash FROM ehash_keysets WHERE keyset_id = ?1",
                    params![keyset_id],
                    |r| r.get(0),
                )
                .map_err(StoreError::from_db)?;
            totals.insert(keyset_id.clone(), total);
        }

        tx.commit().map_err(StoreError::from_db)?;
        Ok(totals)
    }

    /// Atomically try to record a redemption. Returns Ok(true) if the liquidity
    /// was reserved (paid_out_sats incremented), Ok(false) if insufficient liquidity.
    /// This is the atomic check-and-decrement that prevents the TOCTOU race.
    pub async fn try_record_redemption(
        &self,
        keyset_id: &KeysetId,
        ehash_amount: u64,
        sat_amount: u64,
    ) -> Result<bool, StoreError> {
        let conn = self.conn.lock().unwrap();
        let rows = conn
            .execute(
                "UPDATE ehash_keyset_melting
                 SET paid_out_sats = paid_out_sats + ?1,
                     redeemed_ehash = redeemed_ehash + ?2
                 WHERE keyset_id = ?3
                   AND (available_sats - paid_out_sats) >= ?1",
                params![sat_amount, ehash_amount, keyset_id],
            )
            .map_err(StoreError::from_db)?;
        Ok(rows > 0)
    }

    // -----------------------------------------------------------------------
    // Melt redemption ledger
    // -----------------------------------------------------------------------

    /// Reserve liquidity for melt `quote_id`, recording the redemption in the
    /// same transaction as the counter update.
    ///
    /// Idempotent per quote: a quote that already holds a live record
    /// (reserved/dispatching/pending/paid) gets `Existing` and nothing is
    /// reserved twice. A quote whose earlier attempt failed or was rejected is
    /// re-reserved as a retry.
    pub async fn reserve_melt(
        &self,
        quote_id: &str,
        keyset_id: &KeysetId,
        ehash_amount: u64,
        sat_amount: u64,
        payment_hash: &[u8; 32],
    ) -> Result<MeltReserveOutcome, StoreError> {
        let conn = self.conn.lock().unwrap();
        let tx = conn.unchecked_transaction().map_err(StoreError::from_db)?;
        let now = unix_now();

        let existing = get_melt_redemption_with_conn(&tx, quote_id)?;
        if let Some(record) = existing.as_ref() {
            if record.state.is_live() {
                return Ok(MeltReserveOutcome::Existing(record.clone()));
            }
        }

        // A live quote already paying this invoice: never dispatch it twice.
        let hash_in_use: bool = tx
            .query_row(
                &format!(
                    "SELECT 1 FROM ehash_melt_redemptions
                     WHERE payment_hash = ?1 AND quote_id != ?2 AND state IN ({LIVE_STATES})"
                ),
                params![payment_hash.as_slice(), quote_id],
                |_| Ok(true),
            )
            .optional()
            .map_err(StoreError::from_db)?
            .unwrap_or(false);

        let (outcome, state, reserved, reason) = if hash_in_use {
            (
                MeltReserveOutcome::DuplicateHash,
                MeltRedemptionState::Rejected,
                false,
                Some("invoice already being paid by another melt"),
            )
        } else {
            let rows = tx
                .execute(
                    "UPDATE ehash_keyset_melting
                     SET paid_out_sats = paid_out_sats + ?1,
                         redeemed_ehash = redeemed_ehash + ?2
                     WHERE keyset_id = ?3
                       AND (available_sats - paid_out_sats) >= ?1",
                    params![sat_amount, ehash_amount, keyset_id],
                )
                .map_err(StoreError::from_db)?;
            if rows > 0 {
                (
                    MeltReserveOutcome::Reserved,
                    MeltRedemptionState::Reserved,
                    true,
                    None,
                )
            } else {
                (
                    MeltReserveOutcome::Insufficient,
                    MeltRedemptionState::Rejected,
                    false,
                    Some("insufficient liquidity"),
                )
            }
        };

        // A rejected row keeps no payment hash so it can never collide with
        // the live-hash index or be matched by a hash lookup.
        let stored_hash = reserved.then(|| payment_hash.to_vec());
        if existing.is_some() {
            tx.execute(
                "UPDATE ehash_melt_redemptions
                 SET keyset_id = ?2, ehash_amount = ?3, sat_amount = ?4, payment_hash = ?5,
                     state = ?6, reserved = ?7, payment_proof = NULL, failure_reason = ?8,
                     attempts = attempts + 1, updated_at = ?9
                 WHERE quote_id = ?1",
                params![
                    quote_id,
                    keyset_id,
                    ehash_amount,
                    sat_amount,
                    stored_hash,
                    state.as_str(),
                    reserved,
                    reason,
                    now
                ],
            )
            .map_err(StoreError::from_db)?;
        } else {
            tx.execute(
                "INSERT INTO ehash_melt_redemptions
                     (quote_id, keyset_id, ehash_amount, sat_amount, payment_hash, state,
                      reserved, failure_reason, attempts, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, ?9, ?9)",
                params![
                    quote_id,
                    keyset_id,
                    ehash_amount,
                    sat_amount,
                    stored_hash,
                    state.as_str(),
                    reserved,
                    reason,
                    now
                ],
            )
            .map_err(StoreError::from_db)?;
        }

        tx.commit().map_err(StoreError::from_db)?;
        Ok(outcome)
    }

    /// Record a melt that was refused before any liquidity was reserved. Never
    /// overwrites a live record: a quote that may still be paying stays as is.
    pub async fn reject_melt(
        &self,
        quote_id: &str,
        keyset_id: &KeysetId,
        ehash_amount: u64,
        sat_amount: u64,
        reason: &str,
    ) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO ehash_melt_redemptions
                 (quote_id, keyset_id, ehash_amount, sat_amount, payment_hash, state,
                  reserved, failure_reason, attempts, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, NULL, 'rejected', 0, ?5, 1, ?6, ?6)
             ON CONFLICT(quote_id) DO UPDATE SET
                 state = 'rejected', failure_reason = excluded.failure_reason,
                 attempts = attempts + 1, updated_at = excluded.updated_at
             WHERE state IN ('failed', 'rejected')",
            params![
                quote_id,
                keyset_id,
                ehash_amount,
                sat_amount,
                reason,
                unix_now()
            ],
        )
        .map_err(StoreError::from_db)?;
        Ok(())
    }

    /// `reserved -> dispatching`, written before the LN backend is called so a
    /// crash mid-dispatch is never mistaken for "never sent". Returns false
    /// if the record was not in `reserved`.
    pub async fn mark_melt_dispatching(&self, quote_id: &str) -> Result<bool, StoreError> {
        self.set_melt_state(quote_id, "dispatching", "state = 'reserved'")
    }

    /// Record that the LN backend reported the payment as in flight.
    pub async fn mark_melt_pending(&self, quote_id: &str) -> Result<bool, StoreError> {
        self.set_melt_state(quote_id, "pending", "state IN ('dispatching', 'pending')")
    }

    /// Mark a melt paid. The reservation becomes the permanent payout, so the
    /// counters are left as they are. Idempotent.
    pub async fn settle_melt_paid(
        &self,
        quote_id: &str,
        payment_proof: Option<&str>,
    ) -> Result<bool, StoreError> {
        let conn = self.conn.lock().unwrap();
        let rows = conn
            .execute(
                "UPDATE ehash_melt_redemptions
                 SET state = 'paid', payment_proof = COALESCE(?2, payment_proof), updated_at = ?3
                 WHERE quote_id = ?1 AND state IN ('reserved', 'dispatching', 'pending', 'paid')",
                params![quote_id, payment_proof, unix_now()],
            )
            .map_err(StoreError::from_db)?;
        Ok(rows > 0)
    }

    /// Mark a melt failed and release its reservation, exactly once.
    ///
    /// Only call this when the payment definitely never settles. A record that
    /// is already failed/rejected is left alone (no double release), and a
    /// paid record is never failed. Returns true if this call made the change.
    pub async fn fail_melt(&self, quote_id: &str, reason: &str) -> Result<bool, StoreError> {
        let conn = self.conn.lock().unwrap();
        let tx = conn.unchecked_transaction().map_err(StoreError::from_db)?;

        let Some(record) = get_melt_redemption_with_conn(&tx, quote_id)? else {
            return Ok(false);
        };
        match record.state {
            MeltRedemptionState::Failed | MeltRedemptionState::Rejected => return Ok(false),
            MeltRedemptionState::Paid => {
                tracing::error!(
                    quote_id,
                    reason,
                    "Refusing to fail a melt that is already paid"
                );
                return Ok(false);
            }
            _ => {}
        }

        if record.reserved {
            let rows = tx
                .execute(
                    "UPDATE ehash_keyset_melting
                     SET paid_out_sats = paid_out_sats - ?1,
                         redeemed_ehash = redeemed_ehash - ?2
                     WHERE keyset_id = ?3 AND paid_out_sats >= ?1 AND redeemed_ehash >= ?2",
                    params![record.sat_amount, record.ehash_amount, record.keyset_id],
                )
                .map_err(StoreError::from_db)?;
            if rows == 0 {
                // The keyset left Melting (or the counters no longer cover this
                // reservation). Credit the unpaid amount to the expired row so
                // the forfeited totals stay honest.
                let expired = tx
                    .execute(
                        "UPDATE ehash_keyset_expired
                         SET unredeemed_sats = unredeemed_sats + ?1,
                             unredeemed_ehash = unredeemed_ehash + ?2
                         WHERE keyset_id = ?3",
                        params![record.sat_amount, record.ehash_amount, record.keyset_id],
                    )
                    .map_err(StoreError::from_db)?;
                tracing::warn!(
                    quote_id,
                    keyset_id = %record.keyset_id,
                    sat_amount = record.sat_amount,
                    moved_to_expired = expired > 0,
                    "Released melt reservation outside the melting counters"
                );
            }
        }

        tx.execute(
            "UPDATE ehash_melt_redemptions
             SET state = 'failed', reserved = 0, failure_reason = ?2, updated_at = ?3
             WHERE quote_id = ?1",
            params![quote_id, reason, unix_now()],
        )
        .map_err(StoreError::from_db)?;
        tx.commit().map_err(StoreError::from_db)?;
        Ok(true)
    }

    /// Fetch the redemption record for a melt quote.
    pub async fn get_melt_redemption(
        &self,
        quote_id: &str,
    ) -> Result<Option<MeltRedemption>, StoreError> {
        let conn = self.conn.lock().unwrap();
        get_melt_redemption_with_conn(&conn, quote_id)
    }

    /// Fetch the live redemption record paying `payment_hash`, if any.
    pub async fn get_melt_redemption_by_hash(
        &self,
        payment_hash: &[u8; 32],
    ) -> Result<Option<MeltRedemption>, StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            &format!(
                "SELECT {MELT_REDEMPTION_COLUMNS} FROM ehash_melt_redemptions
                 WHERE payment_hash = ?1
                 ORDER BY (state IN ({LIVE_STATES})) DESC, updated_at DESC
                 LIMIT 1"
            ),
            params![payment_hash.as_slice()],
            melt_redemption_from_row,
        )
        .optional()
        .map_err(StoreError::from_db)
    }

    /// Transition a Melting keyset to Expired unless one of its melts is still
    /// in flight. The check and the write happen under one lock, so a melt
    /// cannot reserve against the keyset in between.
    pub async fn expire_melting_if_idle(
        &self,
        keyset_id: &KeysetId,
    ) -> Result<ExpireOutcome, StoreError> {
        let conn = self.conn.lock().unwrap();
        let in_flight: u64 = conn
            .query_row(
                "SELECT COUNT(*) FROM ehash_melt_redemptions
                 WHERE keyset_id = ?1 AND state IN ('reserved', 'dispatching', 'pending')",
                params![keyset_id],
                |r| r.get(0),
            )
            .map_err(StoreError::from_db)?;
        if in_flight > 0 {
            return Ok(ExpireOutcome::InFlight(in_flight));
        }

        let Some(mut lifecycle) = get_with_conn(&conn, keyset_id)? else {
            return Err(StoreError::NotFound(keyset_id.clone()));
        };
        if !matches!(lifecycle.state, KeysetState::Melting { .. }) {
            return Ok(ExpireOutcome::NotMelting);
        }
        lifecycle
            .transition_to_expired()
            .map_err(|e| StoreError::InvalidState(e.to_string()))?;
        write_lifecycle(&conn, &lifecycle, true)?;
        Ok(ExpireOutcome::Expired(lifecycle))
    }

    fn set_melt_state(&self, quote_id: &str, state: &str, guard: &str) -> Result<bool, StoreError> {
        let conn = self.conn.lock().unwrap();
        let rows = conn
            .execute(
                &format!(
                    "UPDATE ehash_melt_redemptions SET state = ?2, updated_at = ?3
                     WHERE quote_id = ?1 AND {guard}"
                ),
                params![quote_id, state, unix_now()],
            )
            .map_err(StoreError::from_db)?;
        Ok(rows > 0)
    }

    // -----------------------------------------------------------------------
    // Orphan bucket
    // -----------------------------------------------------------------------

    pub async fn add_to_orphan_bucket(&self, keyset_id: KeysetId) -> Result<(), StoreError> {
        self.add_to_orphan_bucket_for_tranche(keyset_id, 0).await
    }

    pub async fn add_to_orphan_bucket_for_tranche(
        &self,
        keyset_id: KeysetId,
        tranche_index: usize,
    ) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO ehash_orphan_bucket (keyset_id, tranche_index) VALUES (?1, ?2)",
            params![keyset_id, tranche_index as u64],
        )
        .map_err(StoreError::from_db)?;
        Ok(())
    }

    pub async fn get_orphan_bucket(&self) -> Vec<KeysetId> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare("SELECT keyset_id FROM ehash_orphan_bucket") {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("store.get_orphan_bucket: {e}");
                return vec![];
            }
        };
        stmt.query_map([], |r| r.get(0))
            .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
            .unwrap_or_else(|e| {
                tracing::error!("store.get_orphan_bucket: {e}");
                vec![]
            })
    }

    /// Get orphan bucket entries for a specific tranche.
    pub async fn get_orphan_bucket_for_tranche(&self, tranche_index: usize) -> Vec<KeysetId> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn
            .prepare("SELECT keyset_id FROM ehash_orphan_bucket WHERE tranche_index = ?1")
        {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("store.get_orphan_bucket_for_tranche: {e}");
                return vec![];
            }
        };
        stmt.query_map(params![tranche_index as u64], |r| r.get(0))
            .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
            .unwrap_or_else(|e| {
                tracing::error!("store.get_orphan_bucket_for_tranche: {e}");
                vec![]
            })
    }

    pub async fn clear_orphan_bucket(&self) -> Result<Vec<KeysetId>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let ids: Vec<KeysetId> = conn
            .prepare("SELECT keyset_id FROM ehash_orphan_bucket")
            .map_err(StoreError::from_db)?
            .query_map([], |r| r.get(0))
            .map_err(StoreError::from_db)?
            .collect::<Result<_, _>>()
            .map_err(StoreError::from_db)?;
        conn.execute("DELETE FROM ehash_orphan_bucket", [])
            .map_err(StoreError::from_db)?;
        Ok(ids)
    }

    /// Clear orphan bucket for a specific tranche.
    pub async fn clear_orphan_bucket_for_tranche(
        &self,
        tranche_index: usize,
    ) -> Result<Vec<KeysetId>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let ids: Vec<KeysetId> = conn
            .prepare("SELECT keyset_id FROM ehash_orphan_bucket WHERE tranche_index = ?1")
            .map_err(StoreError::from_db)?
            .query_map(params![tranche_index as u64], |r| r.get(0))
            .map_err(StoreError::from_db)?
            .collect::<Result<_, _>>()
            .map_err(StoreError::from_db)?;
        conn.execute(
            "DELETE FROM ehash_orphan_bucket WHERE tranche_index = ?1",
            params![tranche_index as u64],
        )
        .map_err(StoreError::from_db)?;
        Ok(ids)
    }

    // -----------------------------------------------------------------------
    // Chain tips
    // -----------------------------------------------------------------------

    /// Record a chain tip. `n_bits` is `None` when the sender did not supply one.
    ///
    /// The `prev_hash` column holds the tip's own block hash (the hash new work
    /// builds on). With `prune_on_fork`, a tip whose hash differs from the one
    /// already recorded at the same height is a reorg: every row above it
    /// belongs to the abandoned branch and is deleted in the same transaction,
    /// so `MAX(height)` never reports a tip from a branch the sender has left.
    /// Without it the tip is only upserted and `MAX(height)` cannot go down;
    /// the manager passes `false` for unauthenticated peer tips when the
    /// mint's own node is the authority. Returns the number of stale rows
    /// removed.
    pub async fn record_chain_tip(
        &self,
        height: u64,
        prev_hash: [u8; 32],
        n_bits: Option<u32>,
        prune_on_fork: bool,
    ) -> Result<usize, StoreError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(StoreError::from_db)?;
        let existing: Option<Vec<u8>> = tx
            .query_row(
                "SELECT prev_hash FROM ehash_chain_tips WHERE height = ?1",
                params![height],
                |r| r.get(0),
            )
            .optional()
            .map_err(StoreError::from_db)?;
        let forked =
            prune_on_fork && existing.is_some_and(|h| h.as_slice() != prev_hash.as_slice());

        let removed = if forked {
            tx.execute(
                "DELETE FROM ehash_chain_tips WHERE height > ?1",
                params![height],
            )
            .map_err(StoreError::from_db)?
        } else {
            0
        };

        tx.execute(
            "INSERT INTO ehash_chain_tips (height, prev_hash, n_bits) VALUES (?1, ?2, ?3)
             ON CONFLICT(height) DO UPDATE SET
                 -- Same block: never overwrite a known nBits with NULL.
                 -- A different block: the old nBits belonged to it, not this one.
                 n_bits = CASE WHEN ehash_chain_tips.prev_hash = excluded.prev_hash
                               THEN COALESCE(excluded.n_bits, ehash_chain_tips.n_bits)
                               ELSE excluded.n_bits END,
                 prev_hash = excluded.prev_hash",
            params![height, prev_hash.as_slice(), n_bits],
        )
        .map_err(StoreError::from_db)?;
        tx.commit().map_err(StoreError::from_db)?;

        if removed > 0 {
            debug!(
                height,
                removed, "Reorg at recorded tip height: dropped stale tips above it"
            );
        }
        Ok(removed)
    }

    /// Delete every recorded tip above `height`.
    ///
    /// Called when the mint's own node reports its best tip at `height`: rows
    /// above it are from a branch the node no longer follows (or were claimed
    /// by a peer ahead of the node), and must not count towards the current
    /// height. Returns the number of rows removed.
    pub async fn truncate_chain_tips_above(&self, height: u64) -> Result<usize, StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM ehash_chain_tips WHERE height > ?1",
            params![height],
        )
        .map_err(StoreError::from_db)
    }

    // -----------------------------------------------------------------------
    // Difficulty epoch
    // -----------------------------------------------------------------------

    /// Get the last observed difficulty epoch as `(n_bits, observed_height)`.
    ///
    /// `None` means no epoch has ever been observed — the caller must treat that
    /// as "first observation", not as a retarget.
    pub async fn get_chain_epoch(&self) -> Result<Option<(u32, u64)>, StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT n_bits, observed_height FROM ehash_chain_epoch WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(StoreError::from_db)
    }

    /// Record the current difficulty epoch, replacing any previous value.
    pub async fn set_chain_epoch(
        &self,
        n_bits: u32,
        observed_height: u64,
    ) -> Result<(), StoreError> {
        let observed_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO ehash_chain_epoch (id, n_bits, observed_at, observed_height)
             VALUES (1, ?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET
                 n_bits = excluded.n_bits,
                 observed_at = excluded.observed_at,
                 observed_height = excluded.observed_height",
            params![n_bits, observed_at, observed_height],
        )
        .map_err(StoreError::from_db)?;
        Ok(())
    }

    /// Payout sats carried over from a payout no claimant could take (pre-fee).
    pub async fn get_payout_carryover(&self) -> Result<u64, StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT sats FROM ehash_payout_carryover WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map(|v| v.unwrap_or(0))
        .map_err(StoreError::from_db)
    }

    /// Replace the carried-over payout amount.
    pub async fn set_payout_carryover(&self, sats: u64) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO ehash_payout_carryover (id, sats) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET sats = excluded.sats",
            params![sats],
        )
        .map_err(StoreError::from_db)?;
        Ok(())
    }

    /// Read a metadata value (`None` if the key was never set).
    pub async fn get_meta(&self, key: &str) -> Result<Option<String>, StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT value FROM ehash_meta WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(StoreError::from_db)
    }

    /// Set a metadata value.
    pub async fn set_meta(&self, key: &str, value: &str) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO ehash_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(StoreError::from_db)?;
        Ok(())
    }

    /// One-shot migration of the legacy `ehash` unit (see
    /// [`PayoutTrigger::UnitMigration`]).
    ///
    /// In one transaction, unless `flag_key` is already set: every Active
    /// keyset in the legacy unit moves to Calculating with a `UnitMigration`
    /// trigger and joins the orphan bucket under its tranche, and `flag_key`
    /// is set. Returns the migrated `(keyset_id, tranche_index)` pairs, or
    /// `None` when the flag was already set.
    pub async fn migrate_legacy_active(
        &self,
        flag_key: &str,
    ) -> Result<Option<Vec<(KeysetId, usize)>>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let tx = conn.unchecked_transaction().map_err(StoreError::from_db)?;

        let done = tx
            .query_row(
                "SELECT 1 FROM ehash_meta WHERE key = ?1",
                params![flag_key],
                |_| Ok(()),
            )
            .optional()
            .map_err(StoreError::from_db)?
            .is_some();
        if done {
            return Ok(None);
        }

        let rows: Vec<(KeysetId, u64)> = {
            let mut stmt = tx
                .prepare(
                    "SELECT keyset_id, tranche_index FROM ehash_keysets
                     WHERE state = 'active' AND unit = ?1",
                )
                .map_err(StoreError::from_db)?;
            let mapped = stmt
                .query_map(params![super::state::LEGACY_UNIT], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .map_err(StoreError::from_db)?;
            mapped
                .collect::<Result<Vec<_>, _>>()
                .map_err(StoreError::from_db)?
        };

        let now = unix_now();
        for (keyset_id, tranche_index) in &rows {
            tx.execute(
                "UPDATE ehash_keysets SET state = 'calculating' WHERE keyset_id = ?1",
                params![keyset_id],
            )
            .map_err(StoreError::from_db)?;
            tx.execute(
                "INSERT INTO ehash_keyset_calculating
                     (keyset_id, trigger_type, started_at, started_at_height)
                 VALUES (?1, 'unit_migration', ?2, 0)
                 ON CONFLICT(keyset_id) DO UPDATE SET
                     trigger_type = excluded.trigger_type,
                     started_at = excluded.started_at,
                     started_at_height = excluded.started_at_height",
                params![keyset_id, now],
            )
            .map_err(StoreError::from_db)?;
            tx.execute(
                "INSERT OR IGNORE INTO ehash_orphan_bucket (keyset_id, tranche_index)
                 VALUES (?1, ?2)",
                params![keyset_id, tranche_index],
            )
            .map_err(StoreError::from_db)?;
        }

        tx.execute(
            "INSERT INTO ehash_meta (key, value) VALUES (?1, ?2)",
            params![flag_key, now.to_string()],
        )
        .map_err(StoreError::from_db)?;
        tx.commit().map_err(StoreError::from_db)?;

        Ok(Some(
            rows.into_iter()
                .map(|(id, tranche)| (id, tranche as usize))
                .collect(),
        ))
    }

    pub async fn current_height(&self) -> u64 {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT COALESCE(MAX(height), 0) FROM ehash_chain_tips",
            [],
            |r| r.get(0),
        )
        .unwrap_or_else(|e| {
            tracing::error!("store.current_height: {e}");
            0
        })
    }

    /// Block hash recorded for the chain tip at `height`, if any.
    pub async fn get_chain_tip(&self, height: u64) -> Option<[u8; 32]> {
        let conn = self.conn.lock().unwrap();
        let blob: Vec<u8> = conn
            .query_row(
                "SELECT prev_hash FROM ehash_chain_tips WHERE height = ?1",
                params![height],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or_else(|e| {
                tracing::error!("store.get_chain_tip: {e}");
                None
            })?;

        blob.try_into()
            .map_err(|_| {
                tracing::error!("store.get_chain_tip: prev_hash is not 32 bytes");
            })
            .ok()
    }

    /// The recorded nBits for a height, or `None` if the row is absent or its
    /// nBits is still NULL (recorded by a sender that predates the field).
    #[cfg(test)]
    pub async fn get_chain_tip_n_bits(&self, height: u64) -> Option<u32> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT n_bits FROM ehash_chain_tips WHERE height = ?1",
            params![height],
            |r| r.get::<_, Option<u32>>(0),
        )
        .optional()
        .unwrap_or_else(|e| {
            tracing::error!("store.get_chain_tip_n_bits: {e}");
            None
        })
        .flatten()
    }

    /// Returns the most recently recorded chain tip as (height, prev_hash).
    /// Returns None if no chain tip has been recorded yet.
    pub async fn latest_chain_tip(&self) -> Result<Option<(u64, [u8; 32])>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let row: Option<(u64, Vec<u8>)> = conn
            .query_row(
                "SELECT height, prev_hash FROM ehash_chain_tips ORDER BY height DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(StoreError::from_db)?;

        match row {
            None => Ok(None),
            Some((height, blob)) => {
                let prev_hash = blob.try_into().map_err(|_| {
                    StoreError::Serialization("prev_hash is not 32 bytes".to_string())
                })?;
                Ok(Some((height, prev_hash)))
            }
        }
    }

    #[cfg(test)]
    pub async fn find_block_in_chain(&self, block_hash: &[u8; 32]) -> Option<u64> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT height FROM ehash_chain_tips WHERE prev_hash = ?1",
            params![block_hash.as_slice()],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or_else(|e| {
            tracing::error!("store.find_block_in_chain: {e}");
            None
        })
    }

    pub async fn prune_chain_tips(&self, keep_blocks: u64) -> Result<usize, StoreError> {
        let conn = self.conn.lock().unwrap();
        let pruned = conn
            .execute(
                "DELETE FROM ehash_chain_tips
                 WHERE height < (SELECT MAX(height) FROM ehash_chain_tips) - ?1",
                params![keep_blocks],
            )
            .map_err(StoreError::from_db)?;
        if pruned > 0 {
            debug!("Pruned {} old chain tips", pruned);
        }
        Ok(pruned)
    }

    // -----------------------------------------------------------------------
    // Stats
    // -----------------------------------------------------------------------

    #[cfg(test)]
    pub async fn stats(&self) -> StoreStats {
        let conn = self.conn.lock().unwrap();
        stats_sync(&conn).unwrap_or_else(|e| {
            tracing::error!("store.stats: {e}");
            StoreStats::default()
        })
    }

    // -----------------------------------------------------------------------
    // Private sync helpers
    // -----------------------------------------------------------------------

    fn get_sync(&self, keyset_id: &KeysetId) -> Result<Option<KeysetLifecycle>, StoreError> {
        let conn = self.conn.lock().unwrap();
        get_with_conn(&conn, keyset_id)
    }

    fn get_by_state_str(&self, state: Option<&str>) -> Result<Vec<KeysetLifecycle>, StoreError> {
        let conn = self.conn.lock().unwrap();
        fetch_by_state(&conn, state)
    }
}

// ---------------------------------------------------------------------------
// Free functions (operate on &Connection, used inside Mutex guard)
// ---------------------------------------------------------------------------

fn configure(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA busy_timeout=5000;
         PRAGMA foreign_keys=ON;",
    )
    .map_err(StoreError::from_db)
}

/// Columns of `ehash_keyset_calculating`. Shared by `create_tables` and the
/// `migrate` rebuild that widens the `trigger_type` CHECK.
const CALCULATING_COLUMNS: &str = "
            keyset_id         TEXT    PRIMARY KEY
                REFERENCES ehash_keysets(keyset_id) ON DELETE CASCADE,
            trigger_type      TEXT    NOT NULL
                CHECK(trigger_type IN ('block_found','ln_payment','difficulty_retarget',
                                       'unit_migration')),
            block_hash        BLOB,
            prev_hash         BLOB,
            found_at_height   INTEGER,
            payment_hash      BLOB,
            ln_amount_sats    INTEGER,
            started_at        INTEGER NOT NULL,
            started_at_height INTEGER NOT NULL
        ";

fn create_tables(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch(&format!(
        "
        CREATE TABLE IF NOT EXISTS ehash_keysets (
            keyset_id          TEXT    PRIMARY KEY,
            state              TEXT    NOT NULL
                CHECK(state IN ('active','calculating','orphaned','melting','expired')),
            total_issued_ehash INTEGER NOT NULL DEFAULT 0,
            created_at         INTEGER NOT NULL,
            tranche_index      INTEGER NOT NULL DEFAULT 0,
            notes              TEXT,
            unit               TEXT    NOT NULL DEFAULT 'ehash'
        );

        CREATE TABLE IF NOT EXISTS ehash_keyset_calculating ({CALCULATING_COLUMNS});

        -- One-shot flags and other small key/value metadata.
        CREATE TABLE IF NOT EXISTS ehash_meta (
            key   TEXT PRIMARY KEY,
            value TEXT
        );

        CREATE TABLE IF NOT EXISTS ehash_keyset_orphaned (
            keyset_id           TEXT PRIMARY KEY
                REFERENCES ehash_keysets(keyset_id) ON DELETE CASCADE,
            orphaned_at         INTEGER NOT NULL,
            original_block_hash BLOB    NOT NULL
        );

        CREATE TABLE IF NOT EXISTS ehash_keyset_melting (
            keyset_id          TEXT    PRIMARY KEY
                REFERENCES ehash_keysets(keyset_id) ON DELETE CASCADE,
            ehash_to_sat_ratio REAL    NOT NULL,
            available_sats     INTEGER NOT NULL,
            total_ehash        INTEGER NOT NULL,
            min_melt_sats      INTEGER NOT NULL,
            entered_at         INTEGER NOT NULL,
            entered_at_height  INTEGER NOT NULL DEFAULT 0,
            paid_out_sats      INTEGER NOT NULL DEFAULT 0,
            redeemed_ehash     INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS ehash_keyset_bucketed (
            melting_keyset_id TEXT NOT NULL
                REFERENCES ehash_keysets(keyset_id) ON DELETE CASCADE,
            orphan_keyset_id  TEXT NOT NULL
                REFERENCES ehash_keysets(keyset_id) ON DELETE CASCADE,
            PRIMARY KEY (melting_keyset_id, orphan_keyset_id)
        );

        CREATE TABLE IF NOT EXISTS ehash_keyset_expired (
            keyset_id        TEXT    PRIMARY KEY
                REFERENCES ehash_keysets(keyset_id) ON DELETE CASCADE,
            expired_at       INTEGER NOT NULL,
            unredeemed_ehash INTEGER NOT NULL,
            unredeemed_sats  INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS ehash_orphan_bucket (
            keyset_id     TEXT    PRIMARY KEY
                REFERENCES ehash_keysets(keyset_id) ON DELETE CASCADE,
            tranche_index INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS ehash_chain_tips (
            height    INTEGER PRIMARY KEY,
            prev_hash BLOB    NOT NULL,
            n_bits    INTEGER
        );

        -- Last observed difficulty epoch. Exactly one row (id = 1).
        -- Persisted so a mint restart does not re-detect a phantom retarget.
        CREATE TABLE IF NOT EXISTS ehash_chain_epoch (
            id             INTEGER PRIMARY KEY CHECK (id = 1),
            n_bits         INTEGER NOT NULL,
            observed_at    INTEGER NOT NULL,
            observed_height INTEGER NOT NULL
        );

        -- Payout sats that had no claimant with issuance. Exactly one row
        -- (id = 1); added to the next payout so they are never dropped.
        CREATE TABLE IF NOT EXISTS ehash_payout_carryover (
            id   INTEGER PRIMARY KEY CHECK (id = 1),
            sats INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_ehash_keysets_state
            ON ehash_keysets(state);

        -- One row per melt quote: what was reserved and how the payout ended.
        -- No FK to ehash_keysets: the record must outlive the melting row.
        CREATE TABLE IF NOT EXISTS ehash_melt_redemptions (
            quote_id       TEXT    PRIMARY KEY,
            keyset_id      TEXT    NOT NULL,
            ehash_amount   INTEGER NOT NULL,
            sat_amount     INTEGER NOT NULL,
            payment_hash   BLOB,
            state          TEXT    NOT NULL
                CHECK(state IN ('reserved','dispatching','pending','paid','failed','rejected')),
            reserved       INTEGER NOT NULL,
            payment_proof  TEXT,
            failure_reason TEXT,
            attempts       INTEGER NOT NULL DEFAULT 1,
            created_at     INTEGER NOT NULL,
            updated_at     INTEGER NOT NULL
        );

        CREATE UNIQUE INDEX IF NOT EXISTS idx_melt_redemptions_live_hash
            ON ehash_melt_redemptions(payment_hash)
            WHERE state IN ('reserved','dispatching','pending','paid');

        CREATE INDEX IF NOT EXISTS idx_melt_redemptions_keyset
            ON ehash_melt_redemptions(keyset_id, state);
        "
    ))
    .map_err(StoreError::from_db)
}

fn migrate(conn: &Connection) -> Result<(), StoreError> {
    let has_tranche_index: bool = conn
        .prepare("SELECT 1 FROM pragma_table_info('ehash_keysets') WHERE name = 'tranche_index'")
        .map_err(StoreError::from_db)?
        .exists([])
        .map_err(StoreError::from_db)?;

    if !has_tranche_index {
        info!("Migrating ehash_keysets: adding tranche_index column");
        conn.execute_batch(
            "ALTER TABLE ehash_keysets ADD COLUMN tranche_index INTEGER NOT NULL DEFAULT 0;",
        )
        .map_err(StoreError::from_db)?;
    }

    let has_notes: bool = conn
        .prepare("SELECT 1 FROM pragma_table_info('ehash_keysets') WHERE name = 'notes'")
        .map_err(StoreError::from_db)?
        .exists([])
        .map_err(StoreError::from_db)?;

    if !has_notes {
        info!("Migrating ehash_keysets: adding notes column");
        conn.execute_batch("ALTER TABLE ehash_keysets ADD COLUMN notes TEXT;")
            .map_err(StoreError::from_db)?;
    }

    let has_n_bits: bool = conn
        .prepare("SELECT 1 FROM pragma_table_info('ehash_chain_tips') WHERE name = 'n_bits'")
        .map_err(StoreError::from_db)?
        .exists([])
        .map_err(StoreError::from_db)?;

    if !has_n_bits {
        // Nullable: pre-existing tips were recorded before nBits was on the wire,
        // and "unknown" must stay distinguishable from a real nBits value.
        info!("Migrating ehash_chain_tips: adding n_bits column");
        conn.execute_batch("ALTER TABLE ehash_chain_tips ADD COLUMN n_bits INTEGER;")
            .map_err(StoreError::from_db)?;
    }

    let has_unit: bool = conn
        .prepare("SELECT 1 FROM pragma_table_info('ehash_keysets') WHERE name = 'unit'")
        .map_err(StoreError::from_db)?
        .exists([])
        .map_err(StoreError::from_db)?;

    if !has_unit {
        // Every keyset created before per-tranche units is in the legacy unit.
        info!("Migrating ehash_keysets: adding unit column");
        conn.execute_batch(
            "ALTER TABLE ehash_keysets ADD COLUMN unit TEXT NOT NULL DEFAULT 'ehash';",
        )
        .map_err(StoreError::from_db)?;
    }

    // SQLite cannot alter a CHECK constraint, so widen the trigger_type CHECK
    // for 'unit_migration' by rebuilding the table. Nothing references it.
    let calculating_sql: String = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'ehash_keyset_calculating'",
            [],
            |r| r.get(0),
        )
        .map_err(StoreError::from_db)?;

    if !calculating_sql.contains("unit_migration") {
        info!("Migrating ehash_keyset_calculating: allowing the unit_migration trigger");
        conn.execute_batch(&format!(
            "BEGIN;
             CREATE TABLE ehash_keyset_calculating_new ({CALCULATING_COLUMNS});
             INSERT INTO ehash_keyset_calculating_new
                 (keyset_id, trigger_type, block_hash, prev_hash, found_at_height,
                  payment_hash, ln_amount_sats, started_at, started_at_height)
             SELECT keyset_id, trigger_type, block_hash, prev_hash, found_at_height,
                    payment_hash, ln_amount_sats, started_at, started_at_height
             FROM ehash_keyset_calculating;
             DROP TABLE ehash_keyset_calculating;
             ALTER TABLE ehash_keyset_calculating_new RENAME TO ehash_keyset_calculating;
             COMMIT;"
        ))
        .map_err(StoreError::from_db)?;
    }

    Ok(())
}

const LIVE_STATES: &str = "'reserved', 'dispatching', 'pending', 'paid'";

const MELT_REDEMPTION_COLUMNS: &str = "quote_id, keyset_id, ehash_amount, sat_amount, \
     payment_hash, state, reserved, payment_proof, failure_reason, attempts";

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn get_melt_redemption_with_conn(
    conn: &Connection,
    quote_id: &str,
) -> Result<Option<MeltRedemption>, StoreError> {
    conn.query_row(
        &format!(
            "SELECT {MELT_REDEMPTION_COLUMNS} FROM ehash_melt_redemptions WHERE quote_id = ?1"
        ),
        params![quote_id],
        melt_redemption_from_row,
    )
    .optional()
    .map_err(StoreError::from_db)
}

fn melt_redemption_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MeltRedemption> {
    let state: String = r.get(5)?;
    let payment_hash: Option<Vec<u8>> = r.get(4)?;
    Ok(MeltRedemption {
        quote_id: r.get(0)?,
        keyset_id: r.get(1)?,
        ehash_amount: r.get(2)?,
        sat_amount: r.get(3)?,
        payment_hash: payment_hash.and_then(|h| h.try_into().ok()),
        state: MeltRedemptionState::parse(&state).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                5,
                rusqlite::types::Type::Text,
                format!("unknown melt redemption state {state}").into(),
            )
        })?,
        reserved: r.get(6)?,
        payment_proof: r.get(7)?,
        failure_reason: r.get(8)?,
        attempts: r.get(9)?,
    })
}

fn get_with_conn(
    conn: &Connection,
    keyset_id: &KeysetId,
) -> Result<Option<KeysetLifecycle>, StoreError> {
    let row: Option<(String, u64, u64, u64, Option<String>, String)> = conn
        .query_row(
            "SELECT state, total_issued_ehash, created_at, tranche_index, notes, unit
             FROM ehash_keysets WHERE keyset_id = ?1",
            params![keyset_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .optional()
        .map_err(StoreError::from_db)?;

    let Some((state_str, total_issued_ehash, created_at, tranche_index, notes, unit)) = row else {
        return Ok(None);
    };

    let state = fetch_state(conn, keyset_id, &state_str)?;

    Ok(Some(KeysetLifecycle {
        keyset_id: keyset_id.clone(),
        state,
        total_issued_ehash,
        created_at,
        tranche_index: tranche_index as usize,
        unit,
        notes,
    }))
}

fn fetch_by_state(
    conn: &Connection,
    state: Option<&str>,
) -> Result<Vec<KeysetLifecycle>, StoreError> {
    type Row = (KeysetId, String, u64, u64, u64, Option<String>, String);

    let sql_filtered =
        "SELECT keyset_id, state, total_issued_ehash, created_at, tranche_index, notes, unit
                        FROM ehash_keysets WHERE state = ?1";
    let sql_all =
        "SELECT keyset_id, state, total_issued_ehash, created_at, tranche_index, notes, unit
                   FROM ehash_keysets";

    let rows: Vec<Row> = {
        let mut stmt = conn
            .prepare(if state.is_some() {
                sql_filtered
            } else {
                sql_all
            })
            .map_err(StoreError::from_db)?;

        let mapped = if let Some(s) = state {
            stmt.query_map(params![s], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })
            .map_err(StoreError::from_db)?
            .collect::<Result<Vec<Row>, _>>()
        } else {
            stmt.query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })
            .map_err(StoreError::from_db)?
            .collect::<Result<Vec<Row>, _>>()
        };
        mapped.map_err(StoreError::from_db)?
    };

    let mut out = Vec::with_capacity(rows.len());
    for (keyset_id, state_str, total_issued_ehash, created_at, tranche_index, notes, unit) in rows {
        let state = fetch_state(conn, &keyset_id, &state_str)?;
        out.push(KeysetLifecycle {
            keyset_id,
            state,
            total_issued_ehash,
            created_at,
            tranche_index: tranche_index as usize,
            unit,
            notes,
        });
    }
    Ok(out)
}

fn fetch_state(
    conn: &Connection,
    keyset_id: &KeysetId,
    state_str: &str,
) -> Result<KeysetState, StoreError> {
    match state_str {
        "active" => Ok(KeysetState::Active),

        "calculating" => {
            let row: (
                String,
                Option<Vec<u8>>,
                Option<Vec<u8>>,
                Option<u64>,
                Option<Vec<u8>>,
                Option<u64>,
                u64,
                u64,
            ) = conn
                .query_row(
                    "SELECT trigger_type, block_hash, prev_hash, found_at_height,
                            payment_hash, ln_amount_sats, started_at, started_at_height
                     FROM ehash_keyset_calculating WHERE keyset_id = ?1",
                    params![keyset_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                        ))
                    },
                )
                .map_err(StoreError::from_db)?;

            let (
                trigger_type,
                block_hash,
                prev_hash,
                found_at_height,
                payment_hash,
                ln_amount_sats,
                started_at,
                started_at_height,
            ) = row;

            let trigger = match trigger_type.as_str() {
                "block_found" => PayoutTrigger::BlockFound {
                    block_hash: blob_to_hash32(block_hash, "block_hash")?,
                    prev_hash: blob_to_hash32(prev_hash, "prev_hash")?,
                    found_at_height: found_at_height.unwrap_or(0),
                },
                "ln_payment" => PayoutTrigger::LnPayment {
                    payment_hash: blob_to_hash32(payment_hash, "payment_hash")?,
                    amount_sats: ln_amount_sats.unwrap_or(0),
                },
                "difficulty_retarget" => PayoutTrigger::DifficultyRetarget {
                    retarget_height: found_at_height.unwrap_or(0),
                    new_difficulty: 0.0, // not stored in db, informational only
                },
                "unit_migration" => PayoutTrigger::UnitMigration {
                    migrated_at: started_at,
                },
                other => {
                    return Err(StoreError::Serialization(format!(
                        "unknown trigger_type: {other}"
                    )))
                }
            };

            Ok(KeysetState::Calculating {
                trigger,
                started_at,
                started_at_height,
            })
        }

        "orphaned" => {
            let (orphaned_at, hash_blob): (u64, Vec<u8>) = conn
                .query_row(
                    "SELECT orphaned_at, original_block_hash
                     FROM ehash_keyset_orphaned WHERE keyset_id = ?1",
                    params![keyset_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(StoreError::from_db)?;

            Ok(KeysetState::Orphaned {
                orphaned_at,
                original_block_hash: blob_to_hash32(Some(hash_blob), "original_block_hash")?,
            })
        }

        "melting" => {
            let (
                ratio,
                available_sats,
                total_ehash,
                min_melt_sats,
                entered_at,
                entered_at_height,
                paid_out_sats,
                redeemed_ehash,
            ): (f64, u64, u64, u64, u64, u64, u64, u64) = conn
                .query_row(
                    "SELECT ehash_to_sat_ratio, available_sats, total_ehash, min_melt_sats,
                            entered_at, entered_at_height, paid_out_sats, redeemed_ehash
                     FROM ehash_keyset_melting WHERE keyset_id = ?1",
                    params![keyset_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                        ))
                    },
                )
                .map_err(StoreError::from_db)?;

            let bucketed_keysets: Vec<KeysetId> = conn
                .prepare(
                    "SELECT orphan_keyset_id FROM ehash_keyset_bucketed
                     WHERE melting_keyset_id = ?1",
                )
                .map_err(StoreError::from_db)?
                .query_map(params![keyset_id], |r| r.get(0))
                .map_err(StoreError::from_db)?
                .collect::<Result<_, _>>()
                .map_err(StoreError::from_db)?;

            Ok(KeysetState::Melting {
                ehash_to_sat_ratio: ratio,
                available_sats,
                total_ehash,
                min_melt_sats,
                entered_at,
                entered_at_height,
                bucketed_keysets,
                paid_out_sats,
                redeemed_ehash,
            })
        }

        "expired" => {
            let (expired_at, unredeemed_ehash, unredeemed_sats): (u64, u64, u64) = conn
                .query_row(
                    "SELECT expired_at, unredeemed_ehash, unredeemed_sats
                     FROM ehash_keyset_expired WHERE keyset_id = ?1",
                    params![keyset_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .map_err(StoreError::from_db)?;

            Ok(KeysetState::Expired {
                expired_at,
                unredeemed_ehash,
                unredeemed_sats,
            })
        }

        other => Err(StoreError::Serialization(format!("unknown state: {other}"))),
    }
}

/// Core write: upsert base row, write state-specific row, clean stale rows.
/// `update_only = true` uses UPDATE instead of INSERT OR REPLACE on the base row.
///
/// `total_issued_ehash` is written only when the row is first inserted. After
/// that it changes solely through [`KeysetStore::record_issued`]'s atomic `+=`.
/// Callers write lifecycles they read earlier, and share ingestion credits
/// issuance concurrently from another task; writing the in-memory copy back
/// would overwrite (and lose) any issuance committed in between.
fn write_lifecycle(
    conn: &Connection,
    lc: &KeysetLifecycle,
    update_only: bool,
) -> Result<(), StoreError> {
    let state_str = state_discriminant(&lc.state);
    let tx = conn.unchecked_transaction().map_err(StoreError::from_db)?;

    if update_only {
        tx.execute(
            "UPDATE ehash_keysets
             SET state = ?1, tranche_index = ?2, notes = ?3
             WHERE keyset_id = ?4",
            params![state_str, lc.tranche_index as u64, lc.notes, lc.keyset_id],
        )
        .map_err(StoreError::from_db)?;
    } else {
        tx.execute(
            "INSERT INTO ehash_keysets (keyset_id, state, total_issued_ehash, created_at, tranche_index, notes, unit)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(keyset_id) DO UPDATE SET
                 state              = excluded.state,
                 tranche_index      = excluded.tranche_index,
                 notes              = excluded.notes",
            params![lc.keyset_id, state_str, lc.total_issued_ehash, lc.created_at, lc.tranche_index as u64, lc.notes, lc.unit],
        )
        .map_err(StoreError::from_db)?;
    }

    // Delete stale state-specific rows for states we're no longer in.
    let stale_tables: &[&str] = match &lc.state {
        KeysetState::Active => &[
            "ehash_keyset_calculating",
            "ehash_keyset_orphaned",
            "ehash_keyset_melting",
            "ehash_keyset_expired",
        ],
        KeysetState::Calculating { .. } => &[
            "ehash_keyset_orphaned",
            "ehash_keyset_melting",
            "ehash_keyset_expired",
        ],
        KeysetState::Orphaned { .. } => &[
            "ehash_keyset_calculating",
            "ehash_keyset_melting",
            "ehash_keyset_expired",
        ],
        KeysetState::Melting { .. } => &[
            "ehash_keyset_calculating",
            "ehash_keyset_orphaned",
            "ehash_keyset_expired",
        ],
        KeysetState::Expired { .. } => &[
            "ehash_keyset_calculating",
            "ehash_keyset_orphaned",
            "ehash_keyset_melting",
        ],
    };
    for table in stale_tables {
        tx.execute(
            &format!("DELETE FROM {table} WHERE keyset_id = ?1"),
            params![lc.keyset_id],
        )
        .map_err(StoreError::from_db)?;
    }

    // Write the new state-specific row.
    match &lc.state {
        KeysetState::Active => {}

        KeysetState::Calculating {
            trigger,
            started_at,
            started_at_height,
        } => {
            let (
                trigger_type,
                block_hash,
                prev_hash,
                found_at_height,
                payment_hash,
                ln_amount_sats,
            ) = match trigger {
                PayoutTrigger::BlockFound {
                    block_hash,
                    prev_hash,
                    found_at_height,
                } => (
                    "block_found",
                    Some(block_hash.as_slice().to_vec()),
                    Some(prev_hash.as_slice().to_vec()),
                    Some(*found_at_height),
                    None::<Vec<u8>>,
                    None::<u64>,
                ),
                PayoutTrigger::LnPayment {
                    payment_hash,
                    amount_sats,
                } => (
                    "ln_payment",
                    None,
                    None,
                    None,
                    Some(payment_hash.as_slice().to_vec()),
                    Some(*amount_sats),
                ),
                PayoutTrigger::DifficultyRetarget {
                    retarget_height, ..
                } => (
                    "difficulty_retarget",
                    None,
                    None,
                    Some(*retarget_height),
                    None,
                    None,
                ),
                // migrated_at is the row's started_at
                PayoutTrigger::UnitMigration { .. } => {
                    ("unit_migration", None, None, None, None, None)
                }
            };
            tx.execute(
                "INSERT INTO ehash_keyset_calculating
                     (keyset_id, trigger_type, block_hash, prev_hash, found_at_height,
                      payment_hash, ln_amount_sats, started_at, started_at_height)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(keyset_id) DO UPDATE SET
                     trigger_type=excluded.trigger_type,
                     block_hash=excluded.block_hash,
                     prev_hash=excluded.prev_hash,
                     found_at_height=excluded.found_at_height,
                     payment_hash=excluded.payment_hash,
                     ln_amount_sats=excluded.ln_amount_sats,
                     started_at=excluded.started_at,
                     started_at_height=excluded.started_at_height",
                params![
                    lc.keyset_id,
                    trigger_type,
                    block_hash,
                    prev_hash,
                    found_at_height,
                    payment_hash,
                    ln_amount_sats,
                    started_at,
                    started_at_height
                ],
            )
            .map_err(StoreError::from_db)?;
        }

        KeysetState::Orphaned {
            orphaned_at,
            original_block_hash,
        } => {
            tx.execute(
                "INSERT INTO ehash_keyset_orphaned
                     (keyset_id, orphaned_at, original_block_hash)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(keyset_id) DO UPDATE SET
                     orphaned_at=excluded.orphaned_at,
                     original_block_hash=excluded.original_block_hash",
                params![lc.keyset_id, orphaned_at, original_block_hash.as_slice()],
            )
            .map_err(StoreError::from_db)?;
        }

        KeysetState::Melting {
            ehash_to_sat_ratio,
            available_sats,
            total_ehash,
            min_melt_sats,
            entered_at,
            entered_at_height,
            bucketed_keysets,
            paid_out_sats,
            redeemed_ehash,
        } => {
            tx.execute(
                "INSERT INTO ehash_keyset_melting
                     (keyset_id, ehash_to_sat_ratio, available_sats, total_ehash,
                      min_melt_sats, entered_at, entered_at_height, paid_out_sats, redeemed_ehash)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(keyset_id) DO UPDATE SET
                     ehash_to_sat_ratio=excluded.ehash_to_sat_ratio,
                     available_sats=excluded.available_sats,
                     total_ehash=excluded.total_ehash,
                     min_melt_sats=excluded.min_melt_sats,
                     entered_at=excluded.entered_at,
                     entered_at_height=excluded.entered_at_height,
                     paid_out_sats=excluded.paid_out_sats,
                     redeemed_ehash=excluded.redeemed_ehash",
                params![
                    lc.keyset_id,
                    ehash_to_sat_ratio,
                    available_sats,
                    total_ehash,
                    min_melt_sats,
                    entered_at,
                    entered_at_height,
                    paid_out_sats,
                    redeemed_ehash
                ],
            )
            .map_err(StoreError::from_db)?;

            // Sync bucketed keysets: delete then re-insert.
            tx.execute(
                "DELETE FROM ehash_keyset_bucketed WHERE melting_keyset_id = ?1",
                params![lc.keyset_id],
            )
            .map_err(StoreError::from_db)?;
            for orphan_id in bucketed_keysets {
                tx.execute(
                    "INSERT OR IGNORE INTO ehash_keyset_bucketed
                         (melting_keyset_id, orphan_keyset_id)
                     VALUES (?1, ?2)",
                    params![lc.keyset_id, orphan_id],
                )
                .map_err(StoreError::from_db)?;
            }
        }

        KeysetState::Expired {
            expired_at,
            unredeemed_ehash,
            unredeemed_sats,
        } => {
            tx.execute(
                "INSERT INTO ehash_keyset_expired
                     (keyset_id, expired_at, unredeemed_ehash, unredeemed_sats)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(keyset_id) DO UPDATE SET
                     expired_at=excluded.expired_at,
                     unredeemed_ehash=excluded.unredeemed_ehash,
                     unredeemed_sats=excluded.unredeemed_sats",
                params![lc.keyset_id, expired_at, unredeemed_ehash, unredeemed_sats],
            )
            .map_err(StoreError::from_db)?;
        }
    }

    tx.commit().map_err(StoreError::from_db)?;
    debug!("Wrote keyset {} (state={})", lc.keyset_id, state_str);
    Ok(())
}

#[cfg(test)]
fn stats_sync(conn: &Connection) -> Result<StoreStats, StoreError> {
    let mut stmt = conn
        .prepare(
            "SELECT state, COUNT(*), SUM(total_issued_ehash)
             FROM ehash_keysets GROUP BY state",
        )
        .map_err(StoreError::from_db)?;

    let mut stats = StoreStats::default();
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, usize>(1)?,
                r.get::<_, u64>(2)?,
            ))
        })
        .map_err(StoreError::from_db)?;

    for row in rows {
        let (state, count, issued) = row.map_err(StoreError::from_db)?;
        stats.total_issued_ehash += issued;
        match state.as_str() {
            "active" => stats.active = count,
            "calculating" => stats.calculating = count,
            "orphaned" => stats.orphaned = count,
            "melting" => stats.melting = count,
            "expired" => stats.expired = count,
            _ => {}
        }
    }

    stats.orphan_bucket_size = conn
        .query_row("SELECT COUNT(*) FROM ehash_orphan_bucket", [], |r| r.get(0))
        .map_err(StoreError::from_db)?;

    stats.chain_tips_stored = conn
        .query_row("SELECT COUNT(*) FROM ehash_chain_tips", [], |r| r.get(0))
        .map_err(StoreError::from_db)?;

    stats.current_height = conn
        .query_row(
            "SELECT COALESCE(MAX(height), 0) FROM ehash_chain_tips",
            [],
            |r| r.get(0),
        )
        .map_err(StoreError::from_db)?;

    Ok(stats)
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn state_discriminant(state: &KeysetState) -> &'static str {
    match state {
        KeysetState::Active => "active",
        KeysetState::Calculating { .. } => "calculating",
        KeysetState::Orphaned { .. } => "orphaned",
        KeysetState::Melting { .. } => "melting",
        KeysetState::Expired { .. } => "expired",
    }
}

fn blob_to_hash32(blob: Option<Vec<u8>>, field: &str) -> Result<[u8; 32], StoreError> {
    let b = blob.ok_or_else(|| StoreError::Serialization(format!("{field} is NULL")))?;
    b.try_into()
        .map_err(|_| StoreError::Serialization(format!("{field} is not 32 bytes")))
}

// ---------------------------------------------------------------------------
// StoreStats
// ---------------------------------------------------------------------------

/// Store statistics.
#[cfg(test)]
#[derive(Debug, Clone, Default)]
pub struct StoreStats {
    pub active: usize,
    pub calculating: usize,
    pub orphaned: usize,
    pub melting: usize,
    pub expired: usize,
    pub total_issued_ehash: u64,
    pub orphan_bucket_size: usize,
    pub chain_tips_stored: usize,
    pub current_height: u64,
}

#[cfg(test)]
impl std::fmt::Display for StoreStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "keysets(active={}, calculating={}, orphaned={}, melting={}, expired={}), \
             issued_ehash={}, orphan_bucket={}, chain_tips={}, height={}",
            self.active,
            self.calculating,
            self.orphaned,
            self.melting,
            self.expired,
            self.total_issued_ehash,
            self.orphan_bucket_size,
            self.chain_tips_stored,
            self.current_height
        )
    }
}

// ---------------------------------------------------------------------------
// Melt redemption records
// ---------------------------------------------------------------------------

/// Where a melt payout stands. `Reserved`, `Dispatching` and `Pending` hold
/// liquidity; `Paid` keeps it as the payout; `Failed`/`Rejected` hold none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeltRedemptionState {
    /// Liquidity reserved, LN backend not called yet.
    Reserved,
    /// LN backend called; the outcome is not known.
    Dispatching,
    /// LN backend reported the payment in flight.
    Pending,
    /// Payment settled.
    Paid,
    /// Payment definitely did not settle; reservation released.
    Failed,
    /// Refused before any reservation.
    Rejected,
}

impl MeltRedemptionState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Reserved => "reserved",
            Self::Dispatching => "dispatching",
            Self::Pending => "pending",
            Self::Paid => "paid",
            Self::Failed => "failed",
            Self::Rejected => "rejected",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "reserved" => Self::Reserved,
            "dispatching" => Self::Dispatching,
            "pending" => Self::Pending,
            "paid" => Self::Paid,
            "failed" => Self::Failed,
            "rejected" => Self::Rejected,
            _ => return None,
        })
    }

    /// True while the quote may still pay (or has paid).
    pub fn is_live(&self) -> bool {
        matches!(
            self,
            Self::Reserved | Self::Dispatching | Self::Pending | Self::Paid
        )
    }
}

/// Persisted record of one melt quote's payout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeltRedemption {
    pub quote_id: String,
    pub keyset_id: KeysetId,
    pub ehash_amount: u64,
    pub sat_amount: u64,
    pub payment_hash: Option<[u8; 32]>,
    pub state: MeltRedemptionState,
    /// True while this record holds liquidity in the melting counters.
    pub reserved: bool,
    pub payment_proof: Option<String>,
    pub failure_reason: Option<String>,
    pub attempts: u32,
}

/// Result of [`KeysetStore::reserve_melt`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeltReserveOutcome {
    /// Liquidity reserved; the record is in `Reserved`.
    Reserved,
    /// The quote already has a live record; nothing was reserved.
    Existing(MeltRedemption),
    /// Not enough liquidity left (or the keyset is not Melting).
    Insufficient,
    /// Another live melt is already paying this invoice.
    DuplicateHash,
}

/// Result of [`KeysetStore::expire_melting_if_idle`].
#[derive(Debug, Clone)]
pub enum ExpireOutcome {
    /// The keyset is now Expired.
    Expired(KeysetLifecycle),
    /// This many melts are still in flight; expiry is deferred.
    InFlight(u64),
    /// The keyset was no longer Melting.
    NotMelting,
}

// ---------------------------------------------------------------------------
// StoreError
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("Keyset not found: {0}")]
    NotFound(KeysetId),

    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("Invalid state: {0}")]
    InvalidState(String),
}

impl StoreError {
    fn from_db(e: rusqlite::Error) -> Self {
        StoreError::Db(e)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn in_memory_store() -> KeysetStore {
        KeysetStore::new_in_memory()
    }

    #[tokio::test]
    async fn test_create_and_get() {
        let store = in_memory_store();
        let lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        store.upsert(lifecycle).await.unwrap();

        let retrieved = store.get(&"test_keyset".to_string()).await;
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().keyset_id, "test_keyset");
    }

    #[tokio::test]
    async fn test_get_active() {
        let store = in_memory_store();
        assert!(store.get_active().await.is_none());

        let lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        store.upsert(lifecycle).await.unwrap();

        let active = store.get_active().await;
        assert!(active.is_some());
        assert!(active.unwrap().state.is_active());
    }

    #[tokio::test]
    async fn test_record_issued() {
        let store = in_memory_store();
        let lifecycle = KeysetLifecycle::new_active("test_keyset".to_string(), 0);
        store.upsert(lifecycle).await.unwrap();

        let total = store
            .record_issued(&"test_keyset".to_string(), 1000)
            .await
            .unwrap();
        assert_eq!(total, 1000);

        let total = store
            .record_issued(&"test_keyset".to_string(), 500)
            .await
            .unwrap();
        assert_eq!(total, 1500);
    }

    #[tokio::test]
    async fn test_record_issued_batch_aggregates_duplicate_keysets() {
        let store = in_memory_store();
        store
            .upsert(KeysetLifecycle::new_active("ks0".to_string(), 0))
            .await
            .unwrap();
        store
            .upsert(KeysetLifecycle::new_active("ks1".to_string(), 1))
            .await
            .unwrap();

        let totals = store
            .record_issued_batch(&[
                ("ks0".to_string(), 100),
                ("ks1".to_string(), 200),
                ("ks0".to_string(), 50),
            ])
            .await
            .unwrap();

        assert_eq!(totals.get("ks0"), Some(&150));
        assert_eq!(totals.get("ks1"), Some(&200));
        assert_eq!(
            store
                .get(&"ks0".to_string())
                .await
                .unwrap()
                .total_issued_ehash,
            150
        );
        assert_eq!(
            store
                .get(&"ks1".to_string())
                .await
                .unwrap()
                .total_issued_ehash,
            200
        );
    }

    #[tokio::test]
    async fn test_record_issued_batch_rolls_back_on_missing_keyset() {
        let store = in_memory_store();
        store
            .upsert(KeysetLifecycle::new_active("ks0".to_string(), 0))
            .await
            .unwrap();

        let result = store
            .record_issued_batch(&[("ks0".to_string(), 100), ("missing".to_string(), 50)])
            .await;

        assert!(matches!(result, Err(StoreError::NotFound(id)) if id == "missing"));
        assert_eq!(
            store
                .get(&"ks0".to_string())
                .await
                .unwrap()
                .total_issued_ehash,
            0,
            "a failed batch must not partially credit earlier keysets"
        );
    }

    #[tokio::test]
    async fn test_record_issued_batch_empty_is_noop() {
        let store = in_memory_store();
        let totals = store.record_issued_batch(&[]).await.unwrap();
        assert!(totals.is_empty());
    }

    /// Regression for the payout-zero lost update: a state transition written
    /// from a stale read must not roll back issuance recorded after that read.
    #[tokio::test]
    async fn test_state_write_never_overwrites_issuance() {
        let store = in_memory_store();
        let id = "ks".to_string();
        store
            .upsert(KeysetLifecycle::new_active(id.clone(), 0))
            .await
            .unwrap();
        store.record_issued(&id, 1000).await.unwrap();

        // Snapshot, then a share lands before the snapshot is written back.
        let mut snapshot = store.get(&id).await.unwrap();
        store.record_issued(&id, 500).await.unwrap();

        snapshot
            .transition_to_calculating_block([0x01; 32], [0x02; 32], 10)
            .unwrap();
        store.update(snapshot.clone()).await.unwrap();
        assert_eq!(store.get(&id).await.unwrap().total_issued_ehash, 1500);

        // The upsert path behaves the same once the row exists.
        store.upsert(snapshot).await.unwrap();
        let loaded = store.get(&id).await.unwrap();
        assert_eq!(loaded.total_issued_ehash, 1500);
        assert_eq!(loaded.state.name(), "calculating");
    }

    #[tokio::test]
    async fn test_payout_carryover_persists_across_reopen() {
        let dir = std::env::temp_dir().join(format!(
            "ehash-carryover-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("store.db");

        {
            let store = KeysetStore::new(path.clone()).unwrap();
            assert_eq!(store.get_payout_carryover().await.unwrap(), 0);
            store.set_payout_carryover(980).await.unwrap();
            store.set_payout_carryover(1960).await.unwrap();
        }
        let store = KeysetStore::new(path).unwrap();
        assert_eq!(store.get_payout_carryover().await.unwrap(), 1960);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn test_orphan_bucket() {
        let store = in_memory_store();

        // Insert keysets first (FK constraint)
        store
            .upsert(KeysetLifecycle::new_active("keyset1".to_string(), 0))
            .await
            .unwrap();
        store
            .upsert(KeysetLifecycle::new_active("keyset2".to_string(), 0))
            .await
            .unwrap();

        store
            .add_to_orphan_bucket("keyset1".to_string())
            .await
            .unwrap();
        store
            .add_to_orphan_bucket("keyset2".to_string())
            .await
            .unwrap();

        let bucket = store.get_orphan_bucket().await;
        assert_eq!(bucket.len(), 2);

        let cleared = store.clear_orphan_bucket().await.unwrap();
        assert_eq!(cleared.len(), 2);

        assert!(store.get_orphan_bucket().await.is_empty());
    }

    #[tokio::test]
    async fn test_chain_tips() {
        let store = in_memory_store();
        let hash1 = [0x41u8; 32];
        let hash2 = [0x42u8; 32];

        store
            .record_chain_tip(100, hash1, Some(0x1703_1abc), true)
            .await
            .unwrap();
        store
            .record_chain_tip(101, hash2, None, true)
            .await
            .unwrap();

        assert_eq!(store.current_height().await, 101);
        assert_eq!(store.get_chain_tip(100).await, Some(hash1));
        assert_eq!(store.get_chain_tip(101).await, Some(hash2));
        assert_eq!(store.get_chain_tip(102).await, None);
    }

    /// A re-reported tip must not lose a known nBits.
    ///
    /// Both the Sv2 path and the RPC poller record the same tip, and an older JDC
    /// sends no nBits at all. If the NULL write clobbered the known value, the
    /// retarget comparison would see a fresh epoch and rotate spuriously.
    #[tokio::test]
    async fn test_record_chain_tip_never_clobbers_known_nbits() {
        let store = in_memory_store();
        let hash = [0x41u8; 32];

        // RPC poller sees the tip with nBits.
        store
            .record_chain_tip(100, hash, Some(0x1703_1abc), true)
            .await
            .unwrap();
        assert_eq!(store.get_chain_tip_n_bits(100).await, Some(0x1703_1abc));

        // Old JDC re-reports the same tip with no nBits: value must survive.
        store.record_chain_tip(100, hash, None, true).await.unwrap();
        assert_eq!(
            store.get_chain_tip_n_bits(100).await,
            Some(0x1703_1abc),
            "NULL nBits must not overwrite a known value"
        );

        // A genuinely new nBits for that height does replace it (reorg to a
        // different block at the same height).
        store
            .record_chain_tip(100, hash, Some(0x1702_f0d1), true)
            .await
            .unwrap();
        assert_eq!(store.get_chain_tip_n_bits(100).await, Some(0x1702_f0d1));
    }

    /// nBits-first-seen-as-NULL then filled in later (JDC upgraded mid-run).
    #[tokio::test]
    async fn test_record_chain_tip_backfills_null_nbits() {
        let store = in_memory_store();
        let hash = [0x42u8; 32];

        store.record_chain_tip(200, hash, None, true).await.unwrap();
        assert_eq!(store.get_chain_tip_n_bits(200).await, None);

        store
            .record_chain_tip(200, hash, Some(0x1703_1abc), true)
            .await
            .unwrap();
        assert_eq!(store.get_chain_tip_n_bits(200).await, Some(0x1703_1abc));
    }

    #[tokio::test]
    async fn test_record_chain_tip_conflicting_hash_drops_rows_above() {
        let store = in_memory_store();
        for h in 100..=103u64 {
            store
                .record_chain_tip(h, [h as u8; 32], Some(0x1703_1abc), true)
                .await
                .unwrap();
        }

        // Same block again: nothing removed, nBits kept.
        assert_eq!(
            store
                .record_chain_tip(101, [101u8; 32], None, true)
                .await
                .unwrap(),
            0
        );
        assert_eq!(store.current_height().await, 103);

        // A different block at 101 abandons 102 and 103, and the old nBits
        // (which described the replaced block) is not carried over.
        assert_eq!(
            store
                .record_chain_tip(101, [0xbb; 32], None, true)
                .await
                .unwrap(),
            2
        );
        assert_eq!(store.current_height().await, 101);
        assert_eq!(store.get_chain_tip(101).await, Some([0xbb; 32]));
        assert_eq!(store.get_chain_tip_n_bits(101).await, None);
        assert_eq!(store.get_chain_tip(100).await, Some([100u8; 32]));

        assert_eq!(store.truncate_chain_tips_above(100).await.unwrap(), 1);
        assert_eq!(store.current_height().await, 100);
    }

    #[tokio::test]
    async fn test_record_chain_tip_without_pruning_never_lowers_height() {
        let store = in_memory_store();
        for h in 100..=103u64 {
            store
                .record_chain_tip(h, [h as u8; 32], None, true)
                .await
                .unwrap();
        }

        // A conflicting hash at 101 is stored, but nothing above it is
        // dropped: an upsert-only tip cannot pull MAX(height) down.
        assert_eq!(
            store
                .record_chain_tip(101, [0xbb; 32], None, false)
                .await
                .unwrap(),
            0
        );
        assert_eq!(store.current_height().await, 103);
        assert_eq!(store.get_chain_tip(101).await, Some([0xbb; 32]));

        // Same for a claimed fork far below the recorded tips.
        store
            .record_chain_tip(1, [0x01; 32], None, false)
            .await
            .unwrap();
        store
            .record_chain_tip(1, [0x02; 32], None, false)
            .await
            .unwrap();
        assert_eq!(store.current_height().await, 103);
    }

    #[tokio::test]
    async fn test_set_block_found_position_only_touches_calculating_row() {
        let store = in_memory_store();
        let id: KeysetId = "ks".to_string();
        let block = [0xf0u8; 32];
        let mut lc = KeysetLifecycle::new_active(id.clone(), 0);
        lc.transition_to_calculating_block(block, [0u8; 32], 0)
            .unwrap();
        store.upsert(lc).await.unwrap();

        // Wrong block: untouched.
        assert!(!store
            .set_block_found_position(&id, &[0x01; 32], 500, &[0x02; 32])
            .await
            .unwrap());
        assert!(store
            .set_block_found_position(&id, &block, 500, &[0x02; 32])
            .await
            .unwrap());
        let lc = store.get(&id).await.unwrap();
        match lc.state {
            KeysetState::Calculating {
                trigger:
                    PayoutTrigger::BlockFound {
                        found_at_height,
                        prev_hash,
                        ..
                    },
                started_at_height,
                ..
            } => {
                assert_eq!(found_at_height, 500);
                assert_eq!(started_at_height, 500);
                assert_eq!(prev_hash, [0x02; 32]);
            }
            other => panic!("unexpected state {}", other.name()),
        }

        // Once it has left Calculating, a late backfill is a no-op.
        let mut lc = store.get(&id).await.unwrap();
        lc.transition_to_orphaned(block).unwrap();
        store.update(lc).await.unwrap();
        assert!(!store
            .set_block_found_position(&id, &block, 600, &[0x03; 32])
            .await
            .unwrap());
    }

    /// An existing mint DB predates `ehash_chain_tips.n_bits` and the
    /// `ehash_chain_epoch` table. Upgrading must add both without touching the
    /// tips already recorded — `create_tables` + `migrate` is the real startup
    /// path, and `new_in_memory` skips `migrate`, so exercise it directly.
    #[tokio::test]
    async fn test_migrate_adds_n_bits_to_legacy_chain_tips() {
        let conn = Connection::open_in_memory().expect("in-memory SQLite");
        configure(&conn).unwrap();

        // Old schema: no n_bits column, no epoch table.
        conn.execute_batch(
            "CREATE TABLE ehash_chain_tips (
                 height    INTEGER PRIMARY KEY,
                 prev_hash BLOB    NOT NULL
             );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO ehash_chain_tips (height, prev_hash) VALUES (?1, ?2)",
            params![700_000u64, [0x41u8; 32].as_slice()],
        )
        .unwrap();

        // Startup path: create_tables is a no-op for the existing table, then migrate.
        create_tables(&conn).unwrap();
        migrate(&conn).unwrap();

        let has_n_bits: bool = conn
            .prepare("SELECT 1 FROM pragma_table_info('ehash_chain_tips') WHERE name = 'n_bits'")
            .unwrap()
            .exists([])
            .unwrap();
        assert!(has_n_bits, "migration must add the n_bits column");

        let store = KeysetStore {
            conn: Mutex::new(conn),
        };

        // The pre-existing tip survives, with nBits reading as unknown rather than 0.
        assert_eq!(store.get_chain_tip(700_000).await, Some([0x41u8; 32]));
        assert_eq!(
            store.get_chain_tip_n_bits(700_000).await,
            None,
            "back-filled column must be NULL, not 0 (0 is not a valid target)"
        );

        // And the new epoch table is usable.
        assert_eq!(store.get_chain_epoch().await.unwrap(), None);
        store.set_chain_epoch(0x1703_1abc, 800_352).await.unwrap();
        assert_eq!(
            store.get_chain_epoch().await.unwrap(),
            Some((0x1703_1abc, 800_352))
        );
    }

    /// `migrate` runs on every startup, so it must be idempotent.
    #[tokio::test]
    async fn test_migrate_is_idempotent() {
        let conn = Connection::open_in_memory().expect("in-memory SQLite");
        configure(&conn).unwrap();
        create_tables(&conn).unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();

        let store = KeysetStore {
            conn: Mutex::new(conn),
        };
        store
            .record_chain_tip(100, [0x42u8; 32], Some(0x1703_1abc), true)
            .await
            .unwrap();
        assert_eq!(store.get_chain_tip_n_bits(100).await, Some(0x1703_1abc));
    }

    #[tokio::test]
    async fn test_chain_epoch_roundtrip() {
        let store = in_memory_store();

        // No epoch observed yet — callers must read this as "first observation",
        // never as a retarget.
        assert_eq!(store.get_chain_epoch().await.unwrap(), None);

        store.set_chain_epoch(0x1703_1abc, 800_352).await.unwrap();
        assert_eq!(
            store.get_chain_epoch().await.unwrap(),
            Some((0x1703_1abc, 800_352))
        );

        // Single-row table: a second write replaces rather than appends.
        store.set_chain_epoch(0x1702_f0d1, 802_368).await.unwrap();
        assert_eq!(
            store.get_chain_epoch().await.unwrap(),
            Some((0x1702_f0d1, 802_368))
        );
    }

    #[tokio::test]
    async fn test_find_block_in_chain() {
        let store = in_memory_store();
        let hash = [0x42u8; 32];
        store.record_chain_tip(100, hash, None, true).await.unwrap();

        assert_eq!(store.find_block_in_chain(&hash).await, Some(100));
        assert_eq!(store.find_block_in_chain(&[0x00u8; 32]).await, None);
    }

    #[tokio::test]
    async fn test_prune_chain_tips() {
        let store = in_memory_store();
        for i in 100u64..=110 {
            store
                .record_chain_tip(i, [i as u8; 32], None, true)
                .await
                .unwrap();
        }
        // keep_blocks=5: prune heights < MAX(110) - 5 = 105 → prune 100-104
        let pruned = store.prune_chain_tips(5).await.unwrap();
        assert_eq!(pruned, 5);

        assert!(store.get_chain_tip(104).await.is_none());
        assert!(store.get_chain_tip(105).await.is_some());
    }

    #[tokio::test]
    async fn test_stats() {
        let store = in_memory_store();
        let mut lifecycle = KeysetLifecycle::new_active("keyset1".to_string(), 0);
        lifecycle.record_issued(1000);
        store.upsert(lifecycle).await.unwrap();

        store
            .add_to_orphan_bucket("keyset1".to_string())
            .await
            .unwrap();
        store
            .record_chain_tip(100, [0x42u8; 32], None, true)
            .await
            .unwrap();

        let stats = store.stats().await;
        assert_eq!(stats.active, 1);
        assert_eq!(stats.total_issued_ehash, 1000);
        assert_eq!(stats.orphan_bucket_size, 1);
        assert_eq!(stats.chain_tips_stored, 1);
        assert_eq!(stats.current_height, 100);
    }

    #[tokio::test]
    async fn test_state_roundtrip_calculating_block() {
        let store = in_memory_store();
        let mut lc = KeysetLifecycle::new_active("ks".to_string(), 0);
        lc.transition_to_calculating_block([0x01; 32], [0x02; 32], 42)
            .unwrap();
        store.upsert(lc).await.unwrap();

        let loaded = store.get(&"ks".to_string()).await.unwrap();
        match loaded.state {
            KeysetState::Calculating {
                trigger:
                    PayoutTrigger::BlockFound {
                        block_hash,
                        prev_hash,
                        found_at_height,
                    },
                started_at_height,
                ..
            } => {
                assert_eq!(block_hash, [0x01; 32]);
                assert_eq!(prev_hash, [0x02; 32]);
                assert_eq!(found_at_height, 42);
                assert_eq!(started_at_height, 42);
            }
            other => panic!("unexpected state: {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_state_roundtrip_calculating_ln() {
        let store = in_memory_store();
        let mut lc = KeysetLifecycle::new_active("ks".to_string(), 0);
        lc.transition_to_calculating_ln([0x03; 32], 1_000_000)
            .unwrap();
        store.upsert(lc).await.unwrap();

        let loaded = store.get(&"ks".to_string()).await.unwrap();
        match loaded.state {
            KeysetState::Calculating {
                trigger:
                    PayoutTrigger::LnPayment {
                        payment_hash,
                        amount_sats,
                    },
                ..
            } => {
                assert_eq!(payment_hash, [0x03; 32]);
                assert_eq!(amount_sats, 1_000_000);
            }
            other => panic!("unexpected state: {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_state_roundtrip_orphaned() {
        let store = in_memory_store();
        let mut lc = KeysetLifecycle::new_active("ks".to_string(), 0);
        lc.transition_to_calculating_block([0x01; 32], [0x02; 32], 10)
            .unwrap();
        lc.transition_to_orphaned([0x01; 32]).unwrap();
        store.upsert(lc).await.unwrap();

        let loaded = store.get(&"ks".to_string()).await.unwrap();
        match loaded.state {
            KeysetState::Orphaned {
                original_block_hash,
                ..
            } => {
                assert_eq!(original_block_hash, [0x01; 32]);
            }
            other => panic!("unexpected state: {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_state_roundtrip_melting_with_bucketed() {
        let store = in_memory_store();

        // Insert orphan keyset first (FK for bucketed)
        store
            .upsert(KeysetLifecycle::new_active("orphan_ks".to_string(), 0))
            .await
            .unwrap();

        let mut lc = KeysetLifecycle::new_active("ks".to_string(), 0);
        lc.transition_to_calculating_block([0x01; 32], [0x02; 32], 10)
            .unwrap();
        lc.transition_to_melting(
            0.98,
            980_000,
            1_000_000,
            1000,
            vec!["orphan_ks".to_string()],
            10,
        )
        .unwrap();
        store.upsert(lc).await.unwrap();

        let loaded = store.get(&"ks".to_string()).await.unwrap();
        match loaded.state {
            KeysetState::Melting {
                ehash_to_sat_ratio,
                available_sats,
                bucketed_keysets,
                ..
            } => {
                assert!((ehash_to_sat_ratio - 0.98).abs() < f64::EPSILON);
                assert_eq!(available_sats, 980_000);
                assert_eq!(bucketed_keysets, vec!["orphan_ks"]);
            }
            other => panic!("unexpected state: {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_state_roundtrip_expired() {
        let store = in_memory_store();
        let mut lc = KeysetLifecycle::new_active("ks".to_string(), 0);
        lc.record_issued(1_000_000);
        lc.transition_to_calculating_block([0x01; 32], [0x02; 32], 10)
            .unwrap();
        lc.transition_to_melting(0.98, 980_000, 1_000_000, 1000, vec![], 10)
            .unwrap();
        lc.record_redemption(100_000, 98_000).unwrap();
        lc.transition_to_expired().unwrap();
        store.upsert(lc).await.unwrap();

        let loaded = store.get(&"ks".to_string()).await.unwrap();
        match loaded.state {
            KeysetState::Expired {
                unredeemed_ehash,
                unredeemed_sats,
                ..
            } => {
                assert_eq!(unredeemed_ehash, 900_000);
                assert_eq!(unredeemed_sats, 882_000);
            }
            other => panic!("unexpected state: {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_state_cleanup_on_transition() {
        let store = in_memory_store();
        let mut lc = KeysetLifecycle::new_active("ks".to_string(), 0);
        lc.transition_to_calculating_block([0x01; 32], [0x02; 32], 10)
            .unwrap();
        store.upsert(lc.clone()).await.unwrap();

        // Transition to melting — calculating row should be cleaned up
        lc.transition_to_melting(1.0, 1000, 1000, 10, vec![], 10)
            .unwrap();
        store.update(lc).await.unwrap();

        let conn = store.conn.lock().unwrap();
        let calc_count: usize = conn
            .query_row(
                "SELECT COUNT(*) FROM ehash_keyset_calculating WHERE keyset_id = 'ks'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            calc_count, 0,
            "calculating row should be gone after melting transition"
        );
    }

    #[tokio::test]
    async fn test_try_record_redemption_success() {
        let store = in_memory_store();
        // Create a melting keyset with 1_000_000 available_sats
        let mut lc = KeysetLifecycle::new_active("ks_atomic".to_string(), 0);
        lc.transition_to_calculating_ln([1u8; 32], 1_000_000)
            .unwrap();
        lc.transition_to_melting(0.001, 1_000_000, 1_000_000_000, 1000, vec![], 100)
            .unwrap();
        store.upsert(lc).await.unwrap();

        // Should succeed: 500_000 <= 1_000_000
        assert!(store
            .try_record_redemption(&"ks_atomic".to_string(), 500_000_000, 500_000)
            .await
            .unwrap());

        // Should succeed: 500_000 <= remaining 500_000
        assert!(store
            .try_record_redemption(&"ks_atomic".to_string(), 500_000_000, 500_000)
            .await
            .unwrap());

        // Should fail: 1 > remaining 0
        assert!(!store
            .try_record_redemption(&"ks_atomic".to_string(), 1000, 1)
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn test_try_record_redemption_insufficient_liquidity() {
        let store = in_memory_store();
        let mut lc = KeysetLifecycle::new_active("ks_insuff".to_string(), 0);
        lc.transition_to_calculating_ln([2u8; 32], 100_000).unwrap();
        lc.transition_to_melting(0.001, 100_000, 100_000_000, 1000, vec![], 100)
            .unwrap();
        store.upsert(lc).await.unwrap();

        // Should fail: 200_000 > 100_000
        assert!(!store
            .try_record_redemption(&"ks_insuff".to_string(), 200_000_000, 200_000)
            .await
            .unwrap());

        // Available should be unchanged
        let lc = store.get(&"ks_insuff".to_string()).await.unwrap();
        assert_eq!(lc.remaining_sats(), Some(100_000));
    }

    async fn melting_keyset(store: &KeysetStore, keyset_id: &str, available_sats: u64) {
        let mut lc = KeysetLifecycle::new_active(keyset_id.to_string(), 0);
        lc.transition_to_calculating_ln([3u8; 32], available_sats)
            .unwrap();
        lc.transition_to_melting(
            0.001,
            available_sats,
            available_sats * 1000,
            1000,
            vec![],
            100,
        )
        .unwrap();
        store.upsert(lc).await.unwrap();
    }

    async fn remaining(store: &KeysetStore, keyset_id: &str) -> u64 {
        store
            .get(&keyset_id.to_string())
            .await
            .unwrap()
            .remaining_sats()
            .unwrap()
    }

    #[tokio::test]
    async fn test_fail_melt_releases_exactly_once() {
        let store = in_memory_store();
        let ks = "ks_fail".to_string();
        melting_keyset(&store, &ks, 1_000_000).await;

        let outcome = store
            .reserve_melt("q1", &ks, 600_000_000, 600_000, &[1u8; 32])
            .await
            .unwrap();
        assert_eq!(outcome, MeltReserveOutcome::Reserved);
        assert_eq!(remaining(&store, &ks).await, 400_000);

        assert!(store.fail_melt("q1", "ln failed").await.unwrap());
        assert_eq!(remaining(&store, &ks).await, 1_000_000);
        // A second release is a no-op, not a double credit.
        assert!(!store.fail_melt("q1", "ln failed").await.unwrap());
        assert_eq!(remaining(&store, &ks).await, 1_000_000);

        let record = store.get_melt_redemption("q1").await.unwrap().unwrap();
        assert_eq!(record.state, MeltRedemptionState::Failed);
        assert!(!record.reserved);
        // A missing quote cannot be failed.
        assert!(!store.fail_melt("nope", "x").await.unwrap());
    }

    #[tokio::test]
    async fn test_fail_melt_never_underflows() {
        let store = in_memory_store();
        let ks = "ks_underflow".to_string();
        melting_keyset(&store, &ks, 1_000_000).await;
        store
            .reserve_melt("q1", &ks, 1_000, 1_000, &[1u8; 32])
            .await
            .unwrap();
        // Counters no longer cover the reservation (e.g. edited by hand).
        store
            .conn
            .lock()
            .unwrap()
            .execute(
                "UPDATE ehash_keyset_melting SET paid_out_sats = 10, redeemed_ehash = 10",
                [],
            )
            .unwrap();

        assert!(store.fail_melt("q1", "ln failed").await.unwrap());
        assert_eq!(remaining(&store, &ks).await, 1_000_000 - 10);
    }

    #[tokio::test]
    async fn test_settled_melt_is_never_failed() {
        let store = in_memory_store();
        let ks = "ks_paid".to_string();
        melting_keyset(&store, &ks, 1_000_000).await;
        store
            .reserve_melt("q1", &ks, 2_000, 2_000, &[1u8; 32])
            .await
            .unwrap();
        assert!(store.mark_melt_dispatching("q1").await.unwrap());
        assert!(store
            .settle_melt_paid("q1", Some("preimage"))
            .await
            .unwrap());
        assert!(
            store.settle_melt_paid("q1", None).await.unwrap(),
            "idempotent"
        );

        assert!(!store.fail_melt("q1", "late failure").await.unwrap());
        let record = store.get_melt_redemption("q1").await.unwrap().unwrap();
        assert_eq!(record.state, MeltRedemptionState::Paid);
        assert_eq!(record.payment_proof.as_deref(), Some("preimage"));
        assert_eq!(remaining(&store, &ks).await, 1_000_000 - 2_000);
    }

    #[tokio::test]
    async fn test_reserve_melt_is_idempotent_and_retries_after_failure() {
        let store = in_memory_store();
        let ks = "ks_idem".to_string();
        melting_keyset(&store, &ks, 1_000_000).await;

        assert_eq!(
            store
                .reserve_melt("q1", &ks, 5_000, 5_000, &[1u8; 32])
                .await
                .unwrap(),
            MeltReserveOutcome::Reserved
        );
        let again = store
            .reserve_melt("q1", &ks, 5_000, 5_000, &[1u8; 32])
            .await
            .unwrap();
        assert!(
            matches!(again, MeltReserveOutcome::Existing(ref r) if r.state == MeltRedemptionState::Reserved)
        );
        assert_eq!(
            remaining(&store, &ks).await,
            1_000_000 - 5_000,
            "reserved once"
        );

        store.fail_melt("q1", "ln failed").await.unwrap();
        assert_eq!(
            store
                .reserve_melt("q1", &ks, 5_000, 5_000, &[1u8; 32])
                .await
                .unwrap(),
            MeltReserveOutcome::Reserved
        );
        let record = store.get_melt_redemption("q1").await.unwrap().unwrap();
        assert_eq!(record.attempts, 2);
        assert!(record.reserved);
        assert_eq!(remaining(&store, &ks).await, 1_000_000 - 5_000);
    }

    #[tokio::test]
    async fn test_reserve_melt_rejects_without_reserving() {
        let store = in_memory_store();
        let ks = "ks_reject".to_string();
        melting_keyset(&store, &ks, 10_000).await;

        assert_eq!(
            store
                .reserve_melt("big", &ks, 20_000, 20_000, &[1u8; 32])
                .await
                .unwrap(),
            MeltReserveOutcome::Insufficient
        );
        let record = store.get_melt_redemption("big").await.unwrap().unwrap();
        assert_eq!(record.state, MeltRedemptionState::Rejected);
        assert!(!record.reserved);

        store
            .reserve_melt("q1", &ks, 2_000, 2_000, &[2u8; 32])
            .await
            .unwrap();
        assert_eq!(
            store
                .reserve_melt("q2", &ks, 2_000, 2_000, &[2u8; 32])
                .await
                .unwrap(),
            MeltReserveOutcome::DuplicateHash
        );
        assert_eq!(remaining(&store, &ks).await, 8_000);

        // Once the first quote failed, its invoice may be paid by another quote.
        store.fail_melt("q1", "ln failed").await.unwrap();
        assert_eq!(
            store
                .reserve_melt("q2", &ks, 2_000, 2_000, &[2u8; 32])
                .await
                .unwrap(),
            MeltReserveOutcome::Reserved
        );
        // reject_melt never overwrites a live record.
        store
            .reject_melt("q2", &ks, 2_000, 2_000, "late validation")
            .await
            .unwrap();
        let record = store.get_melt_redemption("q2").await.unwrap().unwrap();
        assert_eq!(record.state, MeltRedemptionState::Reserved);
    }

    #[tokio::test]
    async fn test_expiry_waits_for_in_flight_melts_and_record_survives() {
        let store = in_memory_store();
        let ks = "ks_expire".to_string();
        melting_keyset(&store, &ks, 10_000).await;
        store
            .reserve_melt("q1", &ks, 2_000, 2_000, &[1u8; 32])
            .await
            .unwrap();
        store.mark_melt_dispatching("q1").await.unwrap();

        assert!(matches!(
            store.expire_melting_if_idle(&ks).await.unwrap(),
            ExpireOutcome::InFlight(1)
        ));
        store.fail_melt("q1", "ln failed").await.unwrap();
        let ExpireOutcome::Expired(lc) = store.expire_melting_if_idle(&ks).await.unwrap() else {
            panic!("keyset should expire once idle");
        };
        assert!(matches!(
            lc.state,
            KeysetState::Expired {
                unredeemed_sats: 10_000,
                ..
            }
        ));
        assert!(store.get_melt_redemption("q1").await.unwrap().is_some());
        assert!(matches!(
            store.expire_melting_if_idle(&ks).await.unwrap(),
            ExpireOutcome::NotMelting
        ));
    }

    #[tokio::test]
    async fn test_migrate_adds_melt_redemptions_to_legacy_db() {
        let dir = std::env::temp_dir().join(format!(
            "ehash-melt-migrate-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("store.db");
        {
            let store = KeysetStore::new(path.clone()).unwrap();
            store
                .conn
                .lock()
                .unwrap()
                .execute_batch("DROP TABLE ehash_melt_redemptions;")
                .unwrap();
        }
        let store = KeysetStore::new(path).unwrap();
        melting_keyset(&store, "ks_legacy", 10_000).await;
        assert_eq!(
            store
                .reserve_melt("q1", &"ks_legacy".to_string(), 2_000, 2_000, &[1u8; 32])
                .await
                .unwrap(),
            MeltReserveOutcome::Reserved
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn test_concurrent_reserve_melt_respects_limit() {
        use std::sync::Arc;

        let store = Arc::new(in_memory_store());
        let ks = "ks_concurrent_melt".to_string();
        melting_keyset(&store, &ks, 100_000).await;

        let mut handles = vec![];
        for i in 0..20u8 {
            let store = Arc::clone(&store);
            let ks = ks.clone();
            handles.push(tokio::spawn(async move {
                store
                    .reserve_melt(&format!("q{i}"), &ks, 10_000_000, 10_000, &[i; 32])
                    .await
                    .unwrap()
            }));
        }
        let reserved = futures::future::join_all(handles)
            .await
            .into_iter()
            .filter(|r| matches!(r, Ok(MeltReserveOutcome::Reserved)))
            .count();
        assert_eq!(reserved, 10);
        assert_eq!(remaining(&store, &ks).await, 0);
    }

    #[tokio::test]
    async fn test_concurrent_redemptions_respect_limit() {
        use std::sync::Arc;

        // This test proves the atomic UPDATE prevents overdraw
        let store = Arc::new(in_memory_store());
        let mut lc = KeysetLifecycle::new_active("ks_concurrent".to_string(), 0);
        lc.transition_to_calculating_ln([4u8; 32], 100_000).unwrap();
        lc.transition_to_melting(0.001, 100_000, 100_000_000, 1000, vec![], 100)
            .unwrap();
        store.upsert(lc).await.unwrap();

        // Spawn 20 tasks each trying to redeem 10_000 sats (total 200_000 > available 100_000)
        let mut handles = vec![];
        for _ in 0..20 {
            let store = Arc::clone(&store);
            handles.push(tokio::spawn(async move {
                store
                    .try_record_redemption(&"ks_concurrent".to_string(), 10_000_000, 10_000)
                    .await
                    .unwrap()
            }));
        }

        let results: Vec<bool> = futures::future::join_all(handles)
            .await
            .into_iter()
            .map(|r| r.unwrap())
            .collect();

        let success_count = results.iter().filter(|&&r| r).count();
        // Exactly 10 should succeed (10 * 10_000 = 100_000)
        assert_eq!(
            success_count, 10,
            "Expected exactly 10 successful redemptions, got {}",
            success_count
        );

        // Remaining should be 0
        let lc = store.get(&"ks_concurrent".to_string()).await.unwrap();
        assert_eq!(lc.remaining_sats(), Some(0));
    }

    fn temp_db_path(tag: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "ehash-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        (dir.join("store.db"), dir)
    }

    #[tokio::test]
    async fn test_unit_and_unit_migration_trigger_round_trip() {
        let store = in_memory_store();
        let lc = KeysetLifecycle::new_active("ks_t3".to_string(), 3);
        assert_eq!(lc.unit, "ehash-t3");
        store.upsert(lc).await.unwrap();

        let mut legacy = KeysetLifecycle::new_active("ks_legacy".to_string(), 2);
        legacy.unit = super::super::LEGACY_UNIT.to_string();
        legacy.transition_to_calculating_unit_migration().unwrap();
        store.upsert(legacy.clone()).await.unwrap();

        assert_eq!(
            store.get(&"ks_t3".to_string()).await.unwrap().unit,
            "ehash-t3"
        );
        let loaded = store.get(&"ks_legacy".to_string()).await.unwrap();
        assert_eq!(loaded.unit, "ehash");
        assert!(loaded.is_legacy_unit());
        match loaded.state {
            KeysetState::Calculating {
                trigger: PayoutTrigger::UnitMigration { migrated_at },
                started_at,
                ..
            } => assert_eq!(migrated_at, started_at),
            other => panic!("expected UnitMigration trigger, got {other:?}"),
        }
        assert_eq!(store.get_all().await.len(), 2);
    }

    /// A database from before per-tranche units gains the `unit` column
    /// (backfilled to the legacy unit) and accepts the `unit_migration` trigger.
    #[tokio::test]
    async fn test_migrate_adds_unit_and_widens_trigger_check() {
        let (path, dir) = temp_db_path("unit-migrate");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE ehash_keysets (
                    keyset_id TEXT PRIMARY KEY, state TEXT NOT NULL,
                    total_issued_ehash INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    tranche_index INTEGER NOT NULL DEFAULT 0, notes TEXT);
                 CREATE TABLE ehash_keyset_calculating (
                    keyset_id TEXT PRIMARY KEY
                        REFERENCES ehash_keysets(keyset_id) ON DELETE CASCADE,
                    trigger_type TEXT NOT NULL
                        CHECK(trigger_type IN ('block_found','ln_payment','difficulty_retarget')),
                    block_hash BLOB, prev_hash BLOB, found_at_height INTEGER,
                    payment_hash BLOB, ln_amount_sats INTEGER,
                    started_at INTEGER NOT NULL, started_at_height INTEGER NOT NULL);
                 INSERT INTO ehash_keysets VALUES ('old_active', 'active', 500, 1, 1, NULL);
                 INSERT INTO ehash_keysets VALUES ('old_calc', 'calculating', 700, 1, 0, NULL);
                 INSERT INTO ehash_keyset_calculating
                    VALUES ('old_calc', 'difficulty_retarget', NULL, NULL, 2016, NULL, NULL, 5, 2016);",
            )
            .unwrap();
        }

        let store = KeysetStore::new(path.clone()).unwrap();
        let active = store.get(&"old_active".to_string()).await.unwrap();
        assert_eq!(active.unit, "ehash");
        assert_eq!(active.total_issued_ehash, 500);
        let calc = store.get(&"old_calc".to_string()).await.unwrap();
        assert!(matches!(
            calc.state,
            KeysetState::Calculating {
                trigger: PayoutTrigger::DifficultyRetarget {
                    retarget_height: 2016,
                    ..
                },
                ..
            }
        ));

        let migrated = store
            .migrate_legacy_active("legacy_units_migrated")
            .await
            .unwrap();
        assert_eq!(migrated, Some(vec![("old_active".to_string(), 1)]));
        drop(store);

        // Reopening is a no-op for the schema and keeps the migrated row.
        let store = KeysetStore::new(path).unwrap();
        let active = store.get(&"old_active".to_string()).await.unwrap();
        assert!(matches!(
            active.state,
            KeysetState::Calculating {
                trigger: PayoutTrigger::UnitMigration { .. },
                ..
            }
        ));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The legacy migration moves only Active legacy-unit keysets, buckets
    /// them per tranche, and runs exactly once.
    #[tokio::test]
    async fn test_migrate_legacy_active_runs_once() {
        let store = in_memory_store();
        let legacy = |id: &str, tranche| {
            let mut lc = KeysetLifecycle::new_active(id.to_string(), tranche);
            lc.unit = "ehash".to_string();
            lc
        };
        store.upsert(legacy("legacy_t0", 0)).await.unwrap();
        store.upsert(legacy("legacy_t4", 4)).await.unwrap();
        let mut melting = legacy("legacy_melting", 1);
        melting.record_issued(100);
        melting
            .transition_to_calculating_block([1; 32], [2; 32], 10)
            .unwrap();
        melting
            .transition_to_melting(1.0, 100, 100, 1, vec![], 10)
            .unwrap();
        store.upsert(melting).await.unwrap();
        store
            .upsert(KeysetLifecycle::new_active("new_t0".to_string(), 0))
            .await
            .unwrap();

        let mut migrated = store.migrate_legacy_active("flag").await.unwrap().unwrap();
        migrated.sort();
        assert_eq!(
            migrated,
            vec![("legacy_t0".to_string(), 0), ("legacy_t4".to_string(), 4)]
        );
        assert_eq!(
            store.get_orphan_bucket_for_tranche(4).await,
            vec!["legacy_t4"]
        );
        assert_eq!(
            store.get_orphan_bucket_for_tranche(0).await,
            vec!["legacy_t0"]
        );
        assert!(store
            .get(&"legacy_melting".to_string())
            .await
            .unwrap()
            .state
            .is_melting());
        assert!(store
            .get(&"new_t0".to_string())
            .await
            .unwrap()
            .state
            .is_active());
        assert!(store.get_meta("flag").await.unwrap().is_some());

        // A legacy row that turns up Active later is not migrated again.
        store.upsert(legacy("legacy_late", 2)).await.unwrap();
        assert_eq!(store.migrate_legacy_active("flag").await.unwrap(), None);
        assert!(store
            .get(&"legacy_late".to_string())
            .await
            .unwrap()
            .state
            .is_active());
    }

    #[tokio::test]
    async fn test_meta_round_trip() {
        let store = in_memory_store();
        assert_eq!(store.get_meta("k").await.unwrap(), None);
        store.set_meta("k", "v1").await.unwrap();
        store.set_meta("k", "v2").await.unwrap();
        assert_eq!(store.get_meta("k").await.unwrap().as_deref(), Some("v2"));
    }
}
