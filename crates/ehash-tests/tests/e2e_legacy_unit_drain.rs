//! E2E test: draining the legacy `ehash` unit.
//!
//! Runs an in-process mint (no mining stack):
//! 1. A mint from before tranche units holds legacy `ehash` tokens (one
//!    quote minted, one still PAID) on an Active legacy lifecycle row
//! 2. The current daemon starts on that store: the row moves to Calculating
//!    (`UnitMigration`) and into the tranche's orphan bucket, every tranche
//!    unit gets one Active keyset, and the legacy unit is tombstoned
//! 3. The unminted legacy quote can no longer be minted, and legacy proofs
//!    cannot be swapped (12002)
//! 4. The next LN payout pays the legacy keyset from its signed supply; its
//!    proofs melt in the `ehash` unit (and only in that unit)
//! 5. A further restart does not migrate or tombstone again
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_legacy_unit_drain -- --nocapture

#![cfg(feature = "iroh-transport")]

mod common;

use std::time::Duration;

use common::{invoice, raw_swap, Boot, TestMint};
use ehash_cli::{stored_proof_to_melt, MintClient, MintRedeemer, Quote, StoredProof};
use ehash_mint::{legacy_unit, tranche_unit, KeysetState, PayoutTrigger};
use ehash_tests::helpers::{init_tracing, test_wallet};
use portalloc::port_alloc;
use tokio::time::timeout;
use tracing::info;

const TEST_TIMEOUT: Duration = Duration::from_secs(120);

/// Legacy ehash minted before the upgrade.
const MINTED: u64 = 500;
/// Legacy ehash credited but never minted.
const UNMINTED: u64 = 300;
/// Lightning payment that funds the first post-upgrade payout.
const PAYOUT_SATS: u64 = 5_000;
/// Tranche the legacy keyset served.
const LEGACY_TRANCHE: usize = 1;

fn legacy_quote(id: &str, amount: u64) -> Quote {
    Quote {
        quote: id.to_string(),
        amount,
        unit: "ehash".to_string(),
        state: "PAID".to_string(),
        expiry: None,
        created_at: None,
        description: None,
    }
}

/// The mint's `/v1/keysets` entries of `unit`.
async fn keysets_of_unit(mint_url: &str, unit: &str) -> anyhow::Result<Vec<serde_json::Value>> {
    let body: serde_json::Value = reqwest::get(format!("{mint_url}/v1/keysets"))
        .await?
        .json()
        .await?;
    Ok(body["keysets"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|k| k["unit"] == unit)
        .collect())
}

#[tokio::test]
async fn e2e_legacy_unit_drain() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        let dir = tempfile::tempdir()?;
        let wallet = test_wallet();
        let redeemer_for = |url: &str| MintRedeemer::new(url);

        // Phase 1: a pre-migration mint issues legacy `ehash` tokens.
        let old = TestMint::start(dir.path(), port_alloc(1)?, Boot::PreMigration).await?;
        let legacy_keyset = old
            .cdk
            .active_keyset_for_unit(&legacy_unit())
            .expect("legacy unit has a keyset before the upgrade");
        let minted_quote = old.credit_legacy(&wallet, MINTED, "minted").await?;
        let unminted_quote = old.credit_legacy(&wallet, UNMINTED, "unminted").await?;
        old.upsert_legacy_row(&legacy_keyset, LEGACY_TRANCHE, MINTED + UNMINTED)
            .await?;

        let redeemer = redeemer_for(&old.url);
        let legacy_id = legacy_keyset.parse()?;
        let legacy_keys = redeemer.get_keyset_keys(&legacy_id).await?;
        let proofs = redeemer
            .mint_tokens(
                &legacy_quote(&minted_quote, MINTED),
                legacy_id,
                &legacy_keys,
                &wallet,
            )
            .await?;
        let proofs: Vec<StoredProof> = proofs
            .iter()
            .map(|p| StoredProof::from_proof(p, &old.url))
            .collect();
        assert_eq!(proofs.iter().map(|p| p.amount).sum::<u64>(), MINTED);
        old.stop().await;

        // Phase 2: the upgraded daemon starts on the same store.
        let mint = TestMint::start(dir.path(), port_alloc(1)?, Boot::Full).await?;
        let client = MintClient::new(&mint.url);
        assert_eq!(
            mint.migrated,
            Some(vec![(legacy_keyset.clone(), LEGACY_TRANCHE)]),
            "the Active legacy row is migrated"
        );
        let tombstone = mint.tombstoned.clone().expect("legacy unit tombstoned");

        let row = mint
            .manager
            .store()
            .get(&legacy_keyset)
            .await
            .expect("legacy row");
        assert_eq!(row.unit, "ehash");
        assert!(
            matches!(
                row.state,
                KeysetState::Calculating {
                    trigger: PayoutTrigger::UnitMigration { .. },
                    ..
                }
            ),
            "legacy row should be Calculating(UnitMigration), got {:?}",
            row.state
        );
        assert_eq!(
            mint.manager
                .store()
                .get_orphan_bucket_for_tranche(LEGACY_TRANCHE)
                .await,
            vec![legacy_keyset.clone()],
            "the legacy keyset joins its tranche's orphan bucket"
        );

        // One Active lifecycle keyset per tranche unit, CDK's active one.
        let lifecycle = client.get_keysets_lifecycle().await?;
        for i in 0..common::tranches().len() {
            let unit = tranche_unit(i).to_string();
            let active: Vec<_> = lifecycle
                .iter()
                .filter(|k| k.unit == unit && k.state == "active")
                .collect();
            assert_eq!(active.len(), 1, "unit {unit} has one Active keyset");
            assert_eq!(active[0].tranche_index, i);
            assert_eq!(
                Some(active[0].keyset_id.clone()),
                mint.cdk.active_keyset_for_unit(&tranche_unit(i))
            );
        }

        // The tombstone is CDK-active but expired, so the directory lists no
        // usable legacy keyset.
        let legacy_listed = keysets_of_unit(&mint.url, "ehash").await?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        let live: Vec<_> = legacy_listed
            .iter()
            .filter(|k| k["active"] == true && k["final_expiry"].as_u64().is_none_or(|e| e >= now))
            .collect();
        assert!(live.is_empty(), "no live legacy keyset: {live:?}");
        assert!(legacy_listed.iter().any(|k| k["id"] == tombstone.as_str()));
        let redeemer = redeemer_for(&mint.url);
        assert!(redeemer.active_keyset_for_unit("ehash").await.is_err());

        // Phase 3: the legacy unit signs nothing more.
        for keyset in [&legacy_keyset, &tombstone] {
            let id = keyset.parse()?;
            let keys = redeemer.get_keyset_keys(&id).await?;
            let err = redeemer
                .mint_tokens(&legacy_quote(&unminted_quote, UNMINTED), id, &keys, &wallet)
                .await
                .expect_err("legacy quote minted after the upgrade");
            info!(keyset = %keyset, error = %format!("{err:#}"), "legacy mint refused");
        }
        let t0_active = mint.cdk.active_keyset_for_unit(&tranche_unit(0)).unwrap();
        let (status, body) = raw_swap(&mint.url, &proofs, &t0_active).await?;
        info!(status, %body, "swap of legacy proofs");
        assert_eq!(status, 400);
        assert_eq!(body["code"], 12002, "unexpected refusal: {body}");

        // Phase 4: the next payout pays the bucketed legacy keyset from its
        // signed supply (the unminted credit does not dilute it).
        mint.pay_ln(PAYOUT_SATS, 2).await?;
        let legacy = client
            .get_keysets_lifecycle()
            .await?
            .into_iter()
            .find(|k| k.keyset_id == legacy_keyset)
            .expect("legacy keyset listed");
        assert_eq!(legacy.state, "melting");
        assert_eq!(legacy.outstanding_ehash, Some(MINTED));
        assert_eq!(
            legacy.melt_info.as_ref().unwrap().available_sats,
            PAYOUT_SATS
        );

        let preview = client.melt_preview(&legacy_keyset, MINTED).await?;
        assert!(preview.allowed, "melt refused: {:?}", preview.reason);
        assert_eq!(preview.sat_amount, PAYOUT_SATS);

        let bolt11 = invoice(preview.sat_amount, 2);
        assert!(
            client
                .create_melt_quote_in_unit(&legacy_keyset, "ehash-t1", MINTED, &bolt11)
                .await
                .is_err(),
            "a legacy keyset melts only in the legacy unit"
        );
        let quote = client
            .create_melt_quote(&legacy_keyset, MINTED, &bolt11)
            .await?;
        let melted = client
            .execute_melt(
                &quote.quote,
                proofs.iter().map(stored_proof_to_melt).collect(),
            )
            .await?;
        assert_eq!(melted.state, "PAID");
        mint.stop().await;

        // Phase 5: a restart neither migrates nor tombstones again.
        let legacy_count = {
            let again = TestMint::start(dir.path(), port_alloc(1)?, Boot::Full).await?;
            assert_eq!(again.migrated, None, "migration is one-shot");
            assert_eq!(again.tombstoned, None, "the tombstone survives restarts");
            let row = again.manager.store().get(&legacy_keyset).await.unwrap();
            assert!(matches!(row.state, KeysetState::Melting { .. }));
            let n = keysets_of_unit(&again.url, "ehash").await?.len();
            again.stop().await;
            n
        };
        assert_eq!(legacy_count, legacy_listed.len());

        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
