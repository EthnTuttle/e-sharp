//! E2E test: the swap guard on a rotated (Melting) keyset.
//!
//! Runs an in-process mint (no mining stack):
//! 1. Credits and mints tranche-0 tokens, then pays the mint over Lightning,
//!    which rotates every tranche and moves the proofs' keyset to Melting
//! 2. A swap of those proofs is refused with code 12002
//! 3. An exact send of the same proofs works (no swap), and the receiver
//!    stores them unswapped
//! 4. A melt of part of them with NUT-08 change on the Active keyset is
//!    refused, so melt change cannot move proofs into the next cohort
//! 5. The receiver melts them
//! 6. A swap on the new Active keyset still goes through
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_swap_guard -- --nocapture

#![cfg(feature = "iroh-transport")]

mod common;

use std::time::Duration;

use common::{invoice, raw_melt_with_change, raw_swap, Boot, TestMint};
use ehash_cli::mint::token_store_path;
use ehash_cli::{stored_proof_to_melt, MintClient, MintRedeemer, TokenStore};
use ehash_tests::helpers::{init_tracing, mint_all_quotes, test_wallet};
use portalloc::port_alloc;
use tokio::time::timeout;
use tracing::info;

const TEST_TIMEOUT: Duration = Duration::from_secs(120);

/// ehash credited to the sender, all in tranche 0.
const CREDIT: u64 = 1000;
/// Lightning payment that funds the payout pool.
const PAYOUT_SATS: u64 = 10_000;

#[tokio::test]
async fn e2e_swap_guard_melting_keyset() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        let dir = tempfile::tempdir()?;
        let port = port_alloc(1)?;
        let mint = TestMint::start(dir.path(), port, Boot::Full).await?;
        let client = MintClient::new(&mint.url);

        // Phase 1: mint tranche-0 tokens and save them to the sender's wallet.
        let wallet = test_wallet();
        mint.credit(&wallet, 0, CREDIT, "guard-a").await?;
        let (store, minted) = mint_all_quotes(&mint.url, &wallet).await?;
        assert_eq!(minted, CREDIT);
        let old_keyset = store.proofs[0].keyset_id.clone();
        assert!(store.proofs.iter().all(|p| p.keyset_id == old_keyset));

        let sender_path = dir.path().join("sender").join("wallet.json");
        std::fs::create_dir_all(sender_path.parent().unwrap())?;
        store.save(&token_store_path(&sender_path))?;

        // Phase 2: an LN payment rotates the cohort; the proofs' keyset melts.
        mint.pay_ln(PAYOUT_SATS, 1).await?;
        let keysets = client.get_keysets_lifecycle().await?;
        let old = keysets
            .iter()
            .find(|k| k.keyset_id == old_keyset)
            .expect("old keyset listed");
        assert_eq!(old.state, "melting");
        assert_eq!(old.unit, "ehash-t0");
        assert_eq!(old.outstanding_ehash, Some(CREDIT));
        let new_active = MintRedeemer::new(&mint.url)
            .active_keyset_for_unit("ehash-t0")
            .await?
            .to_string();
        assert_ne!(new_active, old_keyset, "tranche 0 must have rotated");

        // Phase 3: a swap of the Melting proofs is refused by the guard.
        let (status, body) = raw_swap(&mint.url, &store.proofs, &new_active).await?;
        info!(status, %body, "swap of Melting proofs");
        assert_eq!(status, 400);
        assert_eq!(body["code"], 12002, "unexpected refusal: {body}");
        assert!(
            body["detail"]
                .as_str()
                .unwrap_or("")
                .contains("melt or send exact"),
            "unexpected detail: {body}"
        );

        // Phase 4: an exact send of the same proofs needs no swap.
        let token = ehash_cli::send::execute(
            &sender_path,
            CREDIT,
            None,
            Some(&mint.url),
            Some("ehash-t0"),
        )
        .await?;
        assert_eq!(
            TokenStore::load(&token_store_path(&sender_path))?.balance(),
            0
        );

        let receiver_path = dir.path().join("receiver").join("wallet.json");
        std::fs::create_dir_all(receiver_path.parent().unwrap())?;
        let received = ehash_cli::receive::execute(&receiver_path, &token).await?;
        assert_eq!(received, CREDIT);
        let received_store = TokenStore::load(&token_store_path(&receiver_path))?;
        let mut sent: Vec<&str> = store.proofs.iter().map(|p| p.secret.as_str()).collect();
        let mut kept: Vec<&str> = received_store
            .proofs
            .iter()
            .map(|p| p.secret.as_str())
            .collect();
        sent.sort();
        kept.sort();
        assert_eq!(sent, kept, "non-active proofs are stored unswapped");

        // Phase 5: melting part of them with change on the Active keyset is
        // refused, and the proofs stay spendable.
        let part = CREDIT / 2;
        let preview = client.melt_preview(&old_keyset, part).await?;
        assert!(preview.allowed, "melt refused: {:?}", preview.reason);
        let quote = client
            .create_melt_quote(&old_keyset, part, &invoice(preview.sat_amount, 2))
            .await?;
        let (status, body) = raw_melt_with_change(
            &mint.url,
            &quote.quote,
            &received_store.proofs,
            &new_active,
            CREDIT - part,
        )
        .await?;
        info!(status, %body, "melt with change of Melting proofs");
        assert_ne!(status, 200, "melt with change must be refused: {body}");
        let lifecycle = client
            .get_keysets_lifecycle()
            .await?
            .into_iter()
            .find(|k| k.keyset_id == old_keyset)
            .expect("old keyset listed");
        assert_eq!(lifecycle.redeemed_ehash, 0, "nothing was melted");

        // Phase 6: the receiver melts them.
        let preview = client.melt_preview(&old_keyset, CREDIT).await?;
        assert!(preview.allowed, "melt refused: {:?}", preview.reason);
        assert_eq!(
            preview.sat_amount, PAYOUT_SATS,
            "sole claimant takes the pool"
        );
        let quote = client
            .create_melt_quote(&old_keyset, CREDIT, &invoice(preview.sat_amount, 1))
            .await?;
        let inputs = received_store
            .proofs
            .iter()
            .map(stored_proof_to_melt)
            .collect();
        let melted = client.execute_melt(&quote.quote, inputs).await?;
        assert_eq!(melted.state, "PAID");

        let redeemed = client
            .get_keysets_lifecycle()
            .await?
            .into_iter()
            .find(|k| k.keyset_id == old_keyset)
            .expect("old keyset listed")
            .redeemed_ehash;
        assert_eq!(redeemed, CREDIT);

        // Phase 7: the guard lets swaps on the Active keyset through.
        mint.credit(&wallet, 0, 64, "guard-b").await?;
        let (fresh, _) = mint_all_quotes(&mint.url, &wallet).await?;
        assert!(fresh.proofs.iter().all(|p| p.keyset_id == new_active));
        let (status, body) = raw_swap(&mint.url, &fresh.proofs, &new_active).await?;
        assert_eq!(status, 200, "swap on the Active keyset refused: {body}");

        mint.stop().await;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
