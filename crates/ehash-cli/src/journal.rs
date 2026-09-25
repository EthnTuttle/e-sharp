//! Write-ahead journal for blinded outputs sent to the mint.
//!
//! Once the mint signs a mint or swap request, the quote is ISSUED or the
//! inputs are spent, and the proofs can only be rebuilt from the random
//! secrets and blinding factors behind the outputs. Those are therefore
//! written to the token store as a [`PendingOutputs`] entry *before* the
//! request is sent, and the entry is cleared in the same atomic write that
//! stores the resulting proofs.
//!
//! If the process dies (or the save fails) in between, the entry survives
//! and recovery asks the mint for the signatures again (NUT-09 restore),
//! unblinds them and stores the proofs.

use std::collections::HashMap;
use std::str::FromStr;

use anyhow::{anyhow, Context, Result};
use cashu::dhke::construct_proofs;
use cashu::nuts::nut00::{BlindedMessage, PreMintSecrets, Proof};
use cashu::nuts::nut01::Keys;
use cashu::nuts::nut02::Id as KeysetId;
use cashu::nuts::nut09::{RestoreRequest, RestoreResponse};
use cashu::secret::Secret;
use cashu::{Amount, PublicKey, SecretKey};
use serde::{Deserialize, Serialize};

/// Entries with no signatures at the mint are only dropped after this long,
/// so a request still in flight (possibly from another process) is not
/// mistaken for one the mint never saw.
pub const PENDING_DROP_GRACE_SECS: u64 = 300;

/// Number of outgoing tokens kept for recovery.
pub const MAX_OUTGOING: usize = 200;

/// What the pending outputs were requested for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingKind {
    /// NUT-04 mint of a paid quote.
    Mint,
    /// NUT-03 swap (receive, or re-denominating own proofs).
    Swap,
    /// Swap splitting own proofs into a send token and change.
    Send,
}

/// One blinded output with the secrets needed to unblind its signature.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingOutput {
    pub amount: u64,
    pub keyset_id: String,
    /// Blinded message `B_` (hex).
    pub blinded: String,
    /// Proof secret.
    pub secret: String,
    /// Blinding factor `r` (hex).
    pub r: String,
}

/// Outputs sent to the mint whose signatures are not yet stored as proofs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingOutputs {
    pub id: String,
    pub kind: PendingKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_id: Option<String>,
    /// Mint URL recorded on the recovered proofs.
    pub mint_url: String,
    pub created_at: u64,
    /// Secrets of stored proofs spent by this request (swap/send inputs).
    #[serde(default)]
    pub inputs: Vec<String>,
    pub outputs: Vec<PendingOutput>,
}

/// A token handed out of the wallet, kept so a lost display or dropped
/// response does not lose the funds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutgoingToken {
    pub token: String,
    pub amount: u64,
    pub created_at: u64,
    /// Where it went (`send`, `harvest`, ...).
    pub kind: String,
}

impl OutgoingToken {
    pub fn new(token: String, amount: u64, kind: &str) -> Self {
        Self {
            token,
            amount,
            created_at: now_secs(),
            kind: kind.to_string(),
        }
    }
}

/// Error for a request the mint answered with a rejection: the outputs were
/// not signed, so the pending entry can be dropped right away.
#[derive(Debug)]
pub struct MintRejected(pub String);

impl std::fmt::Display for MintRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MintRejected {}

/// Whether a transport error string is a definite rejection from the mint
/// (as formatted by the forge transports), rather than a lost connection.
pub fn is_mint_rejection(err: &str) -> bool {
    err.starts_with("Mint error (")
}

pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

impl PendingOutputs {
    /// Journals the outputs of `premints` (in request order).
    pub fn new(
        kind: PendingKind,
        quote_id: Option<String>,
        mint_url: &str,
        inputs: Vec<String>,
        premints: &[&PreMintSecrets],
    ) -> Self {
        let outputs = premints
            .iter()
            .flat_map(|p| p.secrets.iter())
            .map(|pm| PendingOutput {
                amount: pm.amount.into(),
                keyset_id: pm.blinded_message.keyset_id.to_string(),
                blinded: pm.blinded_message.blinded_secret.to_hex(),
                secret: pm.secret.to_string(),
                r: pm.r.to_secret_hex(),
            })
            .collect();
        Self {
            id: hex::encode(rand::random::<[u8; 16]>()),
            kind,
            quote_id,
            mint_url: mint_url.to_string(),
            created_at: now_secs(),
            inputs,
            outputs,
        }
    }

    /// Seconds since the entry was written.
    pub fn age_secs(&self) -> u64 {
        now_secs().saturating_sub(self.created_at)
    }

    /// NUT-09 request asking the mint for the signatures on these outputs.
    pub fn restore_request(&self) -> Result<RestoreRequest> {
        let outputs = self
            .outputs
            .iter()
            .map(|o| {
                Ok(BlindedMessage::new(
                    Amount::from(o.amount),
                    KeysetId::from_str(&o.keyset_id).context("Invalid keyset ID in journal")?,
                    PublicKey::from_hex(&o.blinded).context("Invalid B_ in journal")?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(RestoreRequest { outputs })
    }

    /// Keysets whose keys are needed to unblind `resp`.
    pub fn signature_keysets(resp: &RestoreResponse) -> Vec<KeysetId> {
        let mut ids: Vec<KeysetId> = resp.signatures.iter().map(|s| s.keyset_id).collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// Unblinds the signatures in a restore response for our outputs.
    ///
    /// Outputs the mint does not return are skipped.
    pub fn proofs_from_restore(
        &self,
        resp: &RestoreResponse,
        keys: &HashMap<KeysetId, Keys>,
    ) -> Result<Vec<Proof>> {
        let by_blinded: HashMap<&str, &PendingOutput> = self
            .outputs
            .iter()
            .map(|o| (o.blinded.as_str(), o))
            .collect();
        let mut proofs = Vec::with_capacity(resp.signatures.len());
        for (output, sig) in resp.outputs.iter().zip(&resp.signatures) {
            let hex = output.blinded_secret.to_hex();
            let Some(ours) = by_blinded.get(hex.as_str()) else {
                continue;
            };
            let keyset_keys = keys
                .get(&sig.keyset_id)
                .ok_or_else(|| anyhow!("No keys for keyset {}", sig.keyset_id))?;
            let secret = Secret::from_str(&ours.secret).context("Invalid secret in journal")?;
            let r = SecretKey::from_hex(&ours.r).context("Invalid r in journal")?;
            proofs.extend(
                construct_proofs(vec![sig.clone()], vec![r], vec![secret], keyset_keys)
                    .context("Failed to unblind restored signature")?,
            );
        }
        Ok(proofs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cashu::amount::SplitTarget;
    use cashu::dhke::sign_message;
    use cashu::nuts::nut00::BlindSignature;
    use std::collections::BTreeMap;

    /// A one-denomination keyset (amounts 1..2^7) with its secret keys.
    fn keyset() -> (KeysetId, BTreeMap<Amount, SecretKey>, Keys) {
        let mut secrets = BTreeMap::new();
        let mut pubs = BTreeMap::new();
        for i in 0..8 {
            let sk = SecretKey::generate();
            pubs.insert(Amount::from(1u64 << i), sk.public_key());
            secrets.insert(Amount::from(1u64 << i), sk);
        }
        let keys = Keys::new(pubs);
        (KeysetId::v1_from_keys(&keys), secrets, keys)
    }

    #[test]
    fn restore_rebuilds_the_proofs_the_mint_signed() {
        let (id, sks, keys) = keyset();
        let fee_and_amounts = (0u64, (0..8).map(|x| 1u64 << x).collect::<Vec<_>>()).into();
        let pre =
            PreMintSecrets::random(id, Amount::from(13), &SplitTarget::None, &fee_and_amounts)
                .unwrap();
        let entry = PendingOutputs::new(PendingKind::Mint, Some("q".into()), "m", vec![], &[&pre]);

        // Round-trips through JSON (what the store persists).
        let entry: PendingOutputs =
            serde_json::from_str(&serde_json::to_string(&entry).unwrap()).unwrap();
        let req = entry.restore_request().unwrap();
        assert_eq!(req.outputs, pre.blinded_messages());

        // The mint signs, the response is lost; restore returns the same sigs.
        let signatures: Vec<BlindSignature> = req
            .outputs
            .iter()
            .map(|b| BlindSignature {
                amount: b.amount,
                keyset_id: id,
                c: sign_message(&sks[&b.amount], &b.blinded_secret).unwrap(),
                dleq: None,
            })
            .collect();
        let resp = RestoreResponse {
            outputs: req.outputs.clone(),
            signatures: signatures.clone(),
        };
        let keys_map = HashMap::from([(id, keys.clone())]);
        let restored = entry.proofs_from_restore(&resp, &keys_map).unwrap();
        let direct = construct_proofs(signatures, pre.rs(), pre.secrets(), &keys).unwrap();
        assert_eq!(restored, direct);
        assert_eq!(
            restored.iter().map(|p| u64::from(p.amount)).sum::<u64>(),
            13
        );
    }

    #[test]
    fn unknown_outputs_are_ignored() {
        let (id, _, keys) = keyset();
        let fee_and_amounts = (0u64, (0..8).map(|x| 1u64 << x).collect::<Vec<_>>()).into();
        let pre = PreMintSecrets::random(id, Amount::from(3), &SplitTarget::None, &fee_and_amounts)
            .unwrap();
        let entry = PendingOutputs::new(PendingKind::Swap, None, "m", vec![], &[&pre]);
        let resp = RestoreResponse {
            outputs: vec![],
            signatures: vec![],
        };
        let restored = entry
            .proofs_from_restore(&resp, &HashMap::from([(id, keys)]))
            .unwrap();
        assert!(restored.is_empty());
    }
}
