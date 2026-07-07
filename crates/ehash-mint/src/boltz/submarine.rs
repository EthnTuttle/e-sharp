//! Submarine swap (on-chain → LN) operations.

use std::str::FromStr;

use super::BoltzService;
use super::types::{SwapStatus, SwapType};
use crate::error::Error;

use boltz_client::boltz::CreateSubmarineRequest;
use boltz_client::bitcoin::secp256k1::{Keypair, Secp256k1};
use boltz_client::bitcoin::PublicKey;
use rusqlite::params;
use tracing::info;

/// Result of initiating a submarine swap.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SubmarineSwapCreated {
    pub swap_id: String,
    pub lockup_address: String,
    pub expected_amount: u64,
    pub bip21: Option<String>,
    pub timeout_block_height: u32,
}

impl BoltzService {
    /// Create a submarine swap: we send funds on-chain to Boltz and they pay our LN invoice.
    pub async fn create_submarine_swap(
        &self,
        invoice: &str,
    ) -> Result<SubmarineSwapCreated, Error> {
        let secp = Secp256k1::new();
        let refund_keys = Keypair::new(&secp, &mut rand::thread_rng());

        let (from, to) = self.pair_strings_submarine();

        let refund_public_key = PublicKey::new(refund_keys.public_key());

        let req = CreateSubmarineRequest {
            from,
            to,
            invoice: invoice.to_string(),
            refund_public_key,
            pair_hash: None,
            referral_id: None,
            webhook: None,
        };

        let resp = self.client.post_swap_req(&req).await
            .map_err(|e| Error::Boltz(format!("create submarine swap: {e}")))?;

        let swap_id = resp.id.clone();
        let lockup_address = resp.address.clone();
        let expected_amount = resp.expected_amount;
        let timeout_block_height = resp.timeout_block_height;

        // Parse invoice amount for DB record
        let amount_sats = boltz_client::Bolt11Invoice::from_str(invoice)
            .ok()
            .and_then(|inv| inv.amount_milli_satoshis())
            .map(|msat| msat / 1000)
            .unwrap_or(expected_amount);

        // Persist to DB
        let conn = self.db.lock().map_err(|e| Error::Boltz(format!("db lock: {e}")))?;
        conn.execute(
            "INSERT INTO ehash_boltz_swaps (id, swap_type, status, amount_sats, preimage_hash, secret_key, invoice, lockup_address, timeout_block_height)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                swap_id,
                SwapType::Submarine.as_str(),
                SwapStatus::Created.as_str(),
                amount_sats as i64,
                "", // preimage_hash not applicable for submarine (Boltz knows it)
                hex::encode(refund_keys.secret_key().secret_bytes()),
                invoice,
                lockup_address,
                timeout_block_height,
            ],
        ).map_err(|e| Error::Boltz(format!("insert swap: {e}")))?;

        info!(swap_id = %swap_id, amount_sats, "Submarine swap created");

        Ok(SubmarineSwapCreated {
            swap_id,
            lockup_address,
            expected_amount,
            bip21: Some(resp.bip21),
            timeout_block_height: timeout_block_height as u32,
        })
    }
}
