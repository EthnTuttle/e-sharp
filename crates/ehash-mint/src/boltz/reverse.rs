//! Reverse swap (LN → on-chain) operations.

use super::BoltzService;
use super::types::{SwapStatus, SwapType};
use crate::error::Error;

use boltz_client::boltz::CreateReverseRequest;
use boltz_client::util::secrets::Preimage;
use boltz_client::bitcoin::secp256k1::{Keypair, Secp256k1};
use boltz_client::bitcoin::hashes::Hash;
use boltz_client::bitcoin::PublicKey;
use rusqlite::params;
use tracing::info;

/// Result of initiating a reverse swap.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ReverseSwapCreated {
    pub swap_id: String,
    pub invoice: String,
    pub onchain_amount: u64,
    pub lockup_address: String,
    pub timeout_block_height: u32,
}

impl BoltzService {
    /// Create a reverse swap: we pay a Boltz LN invoice and Boltz locks funds on-chain for us to claim.
    pub async fn create_reverse_swap(
        &self,
        amount_sats: u64,
    ) -> Result<ReverseSwapCreated, Error> {
        let secp = Secp256k1::new();
        let keys = Keypair::new(&secp, &mut rand::thread_rng());
        let preimage = Preimage::random();

        let (from, to) = self.pair_strings_reverse();

        let claim_public_key = PublicKey::new(keys.public_key());

        let req = CreateReverseRequest {
            from,
            to,
            claim_public_key,
            invoice_amount: Some(amount_sats),
            preimage_hash: Some(preimage.sha256),
            invoice: None,
            description: None,
            description_hash: None,
            address: None,
            address_signature: None,
            referral_id: None,
            webhook: None,
        };

        let resp = self.client.post_reverse_req(req).await
            .map_err(|e| Error::Boltz(format!("create reverse swap: {e}")))?;

        let swap_id = resp.id.clone();
        let invoice = resp.invoice.clone().unwrap_or_default();
        let lockup_address = resp.lockup_address.clone();
        let onchain_amount = resp.onchain_amount;
        let timeout_block_height = resp.timeout_block_height;

        // Persist to DB
        let conn = self.db.lock().map_err(|e| Error::Boltz(format!("db lock: {e}")))?;
        conn.execute(
            "INSERT INTO ehash_boltz_swaps (id, swap_type, status, amount_sats, preimage_hash, preimage, secret_key, invoice, lockup_address, timeout_block_height)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                swap_id,
                SwapType::Reverse.as_str(),
                SwapStatus::Created.as_str(),
                amount_sats as i64,
                hex::encode(preimage.sha256.to_byte_array()),
                hex::encode(preimage.bytes.unwrap_or([0u8; 32])),
                hex::encode(keys.secret_key().secret_bytes()),
                invoice,
                lockup_address,
                timeout_block_height,
            ],
        ).map_err(|e| Error::Boltz(format!("insert swap: {e}")))?;

        info!(swap_id = %swap_id, amount_sats, "Reverse swap created");

        Ok(ReverseSwapCreated {
            swap_id,
            invoice,
            onchain_amount,
            lockup_address,
            timeout_block_height,
        })
    }
}
