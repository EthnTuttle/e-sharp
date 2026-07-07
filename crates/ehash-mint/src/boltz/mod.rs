//! Boltz atomic swap integration for Lightning channel liquidity management.
//!
//! Provides reverse swaps (LN → on-chain, drains outbound capacity) and
//! submarine swaps (on-chain → LN, restores outbound capacity) via the
//! Boltz exchange API v2.

pub mod reverse;
pub mod submarine;
pub mod types;

use crate::config::BoltzConfig;
use crate::error::Error;
use types::{ClaimChain, SwapRecord, SwapStatus, SwapType};

use boltz_client::boltz::BoltzApiClientV2;
use rusqlite::{params, Connection};
use std::sync::Mutex;
use tracing::info;

/// Core service managing Boltz swap state and API interaction.
pub struct BoltzService {
    client: BoltzApiClientV2,
    network: String,
    claim_chain: ClaimChain,
    db: Mutex<Connection>,
}

impl BoltzService {
    /// Create a new BoltzService from config, opening a DB connection to the given path.
    pub fn new(config: &BoltzConfig, db_path: &std::path::Path) -> Result<Self, Error> {
        let base_url = match config.network.as_str() {
            "testnet" => "https://api.testnet.boltz.exchange/v2".to_string(),
            "regtest" => "http://127.0.0.1:9001/v2".to_string(),
            _ => "https://api.boltz.exchange/v2".to_string(),
        };

        let client = BoltzApiClientV2::new(base_url, None);
        let claim_chain = ClaimChain::from_str(&config.claim_chain);

        let conn = Connection::open(db_path)
            .map_err(|e| Error::Boltz(format!("open boltz db: {e}")))?;
        configure_db(&conn)?;
        create_tables(&conn)?;

        info!(
            network = %config.network,
            claim_chain = ?claim_chain,
            "Boltz service initialized"
        );

        Ok(Self {
            client,
            network: config.network.clone(),
            claim_chain,
            db: Mutex::new(conn),
        })
    }

    /// Get pair strings for reverse swaps (from=LN, to=chain).
    fn pair_strings_reverse(&self) -> (String, String) {
        let to = match self.claim_chain {
            ClaimChain::Liquid => "L-BTC",
            ClaimChain::Bitcoin => "BTC",
        };
        ("BTC".to_string(), to.to_string())
    }

    /// Get pair strings for submarine swaps (from=chain, to=LN).
    fn pair_strings_submarine(&self) -> (String, String) {
        let from = match self.claim_chain {
            ClaimChain::Liquid => "L-BTC",
            ClaimChain::Bitcoin => "BTC",
        };
        (from.to_string(), "BTC".to_string())
    }

    /// List all swaps, optionally filtered by terminal/active status.
    pub fn list_swaps(&self, active_only: bool) -> Result<Vec<SwapRecord>, Error> {
        let conn = self.db.lock().map_err(|e| Error::Boltz(format!("db lock: {e}")))?;
        let mut stmt = conn.prepare(
            "SELECT id, swap_type, status, amount_sats, invoice, lockup_address, claim_txid, timeout_block_height, created_at
             FROM ehash_boltz_swaps ORDER BY created_at DESC"
        ).map_err(|e| Error::Boltz(format!("prepare: {e}")))?;

        let rows = stmt.query_map([], |row| {
            Ok(SwapRecord {
                id: row.get(0)?,
                swap_type: SwapType::from_db(&row.get::<_, String>(1)?),
                status: SwapStatus::from_db(&row.get::<_, String>(2)?),
                amount_sats: row.get::<_, i64>(3)? as u64,
                invoice: row.get(4)?,
                lockup_address: row.get(5)?,
                claim_txid: row.get(6)?,
                timeout_block_height: row.get::<_, Option<i64>>(7)?.map(|v| v as u32),
                created_at: row.get(8)?,
            })
        }).map_err(|e| Error::Boltz(format!("query: {e}")))?;

        let mut swaps = Vec::new();
        for row in rows {
            let swap = row.map_err(|e| Error::Boltz(format!("row: {e}")))?;
            if active_only && swap.status.is_terminal() {
                continue;
            }
            swaps.push(swap);
        }
        Ok(swaps)
    }

    /// Get a single swap by ID.
    pub fn get_swap(&self, swap_id: &str) -> Result<Option<SwapRecord>, Error> {
        let conn = self.db.lock().map_err(|e| Error::Boltz(format!("db lock: {e}")))?;
        let mut stmt = conn.prepare(
            "SELECT id, swap_type, status, amount_sats, invoice, lockup_address, claim_txid, timeout_block_height, created_at
             FROM ehash_boltz_swaps WHERE id = ?1"
        ).map_err(|e| Error::Boltz(format!("prepare: {e}")))?;

        let result = stmt.query_row(params![swap_id], |row| {
            Ok(SwapRecord {
                id: row.get(0)?,
                swap_type: SwapType::from_db(&row.get::<_, String>(1)?),
                status: SwapStatus::from_db(&row.get::<_, String>(2)?),
                amount_sats: row.get::<_, i64>(3)? as u64,
                invoice: row.get(4)?,
                lockup_address: row.get(5)?,
                claim_txid: row.get(6)?,
                timeout_block_height: row.get::<_, Option<i64>>(7)?.map(|v| v as u32),
                created_at: row.get(8)?,
            })
        });

        match result {
            Ok(swap) => Ok(Some(swap)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(Error::Boltz(format!("query: {e}"))),
        }
    }

    /// Update status of a swap in the DB.
    pub fn update_status(&self, swap_id: &str, status: SwapStatus) -> Result<(), Error> {
        let conn = self.db.lock().map_err(|e| Error::Boltz(format!("db lock: {e}")))?;
        conn.execute(
            "UPDATE ehash_boltz_swaps SET status = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![status.as_str(), swap_id],
        ).map_err(|e| Error::Boltz(format!("update status: {e}")))?;
        Ok(())
    }

    /// Update claim txid on a swap.
    pub fn set_claim_txid(&self, swap_id: &str, txid: &str) -> Result<(), Error> {
        let conn = self.db.lock().map_err(|e| Error::Boltz(format!("db lock: {e}")))?;
        conn.execute(
            "UPDATE ehash_boltz_swaps SET claim_txid = ?1, status = ?2, updated_at = datetime('now') WHERE id = ?3",
            params![txid, SwapStatus::Claimed.as_str(), swap_id],
        ).map_err(|e| Error::Boltz(format!("set claim txid: {e}")))?;
        Ok(())
    }

    /// Get the Boltz info for the HTTP endpoint.
    pub async fn get_info(&self) -> types::BoltzInfoResponse {
        let limits = self.client.get_reverse_pairs().await.ok().and_then(|pairs| {
            let pair = match self.claim_chain {
                ClaimChain::Bitcoin => pairs.get_btc_to_btc_pair(),
                ClaimChain::Liquid => pairs.get_btc_to_lbtc_pair(),
            };
            pair.map(|p| types::BoltzLimits {
                minimal: p.limits.minimal,
                maximal: p.limits.maximal,
            })
        });

        types::BoltzInfoResponse {
            enabled: true,
            network: self.network.clone(),
            claim_chain: match self.claim_chain {
                ClaimChain::Bitcoin => "bitcoin".to_string(),
                ClaimChain::Liquid => "liquid".to_string(),
            },
            limits,
        }
    }
}

fn configure_db(conn: &Connection) -> Result<(), Error> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA busy_timeout = 5000;
         PRAGMA foreign_keys = ON;"
    ).map_err(|e| Error::Boltz(format!("configure db: {e}")))?;
    Ok(())
}

fn create_tables(conn: &Connection) -> Result<(), Error> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS ehash_boltz_swaps (
            id TEXT PRIMARY KEY,
            swap_type TEXT NOT NULL,
            status TEXT NOT NULL,
            amount_sats INTEGER NOT NULL,
            preimage_hash TEXT NOT NULL DEFAULT '',
            preimage TEXT DEFAULT '',
            secret_key TEXT DEFAULT '',
            invoice TEXT,
            lockup_address TEXT,
            claim_txid TEXT,
            timeout_block_height INTEGER,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );"
    ).map_err(|e| Error::Boltz(format!("create tables: {e}")))?;
    Ok(())
}
