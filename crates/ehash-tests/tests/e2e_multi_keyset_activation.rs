//! E2E test: one rotation gives every tranche unit exactly one new Active keyset.
//!
//! Each tranche has its own Cashu unit (`ehash-t{i}`) and CDK keeps one
//! active keyset per unit. A payout rotates every tranche at once: the old
//! keysets leave the Active state and each unit gets a fresh active keyset.
//!
//! The test:
//! 1. Starts the environment and mines until PAID quotes exist
//! 2. Records the Active keyset of every tranche unit (exactly one each)
//! 3. Triggers rotation via BOLT12; every old keyset reaches "melting"
//! 4. Verifies each unit has exactly one new Active keyset
//! 5. Mints the pre-rotation quotes: they sign on the new active keyset of
//!    their unit, so the old keysets hold no signed supply (the tokens are
//!    paid from the next payout, which uses signed supply)
//! 6. Checks /v1/keysets reports one active keyset per tranche unit, and the
//!    legacy `ehash` unit only as an expired tombstone
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_multi_keyset_activation -- --nocapture --ignored

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use ehash_cli::{KeysetLifecycleInfo, MintClient};
use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    get_bolt12_offer, init_tracing, mint_all_quotes, pay_bolt12_offer_via_cln, start_mujina,
    test_wallet_with_hpub, tranche_units, wait_for_keyset_id_state, wait_for_mint_api,
    wait_for_quotes,
};
use tokio::time::{sleep, timeout};
use tracing::info;

const TEST_TIMEOUT: Duration = Duration::from_secs(300);

const CHECK_INTERVAL_SECS: u64 = 2;

/// The single Active lifecycle keyset of each of `units`.
fn active_by_unit(keysets: &[KeysetLifecycleInfo], units: &[String]) -> HashMap<String, String> {
    units
        .iter()
        .map(|unit| {
            let active: Vec<_> = keysets
                .iter()
                .filter(|k| &k.unit == unit && k.state == "active")
                .collect();
            assert_eq!(
                active.len(),
                1,
                "unit {unit} must have exactly one Active keyset, got {active:?}"
            );
            (unit.clone(), active[0].keyset_id.clone())
        })
        .collect()
}

#[tokio::test]
#[ignore]
async fn test_rotation_gives_one_active_keyset_per_unit() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: one active keyset per unit across a rotation");

        let (wallet, hpub) = test_wallet_with_hpub();

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.lnd.enabled = true;
        config.cln.enabled = true;
        config.mujina.forced_rate = 10;
        config.mujina.threads = 1;
        config.ehash_mint.state_check_interval_secs = Some(CHECK_INTERVAL_SECS);

        info!("Starting ehash-dev environment...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        let client = MintClient::new(&mint_url);
        let units = tranche_units(&mint_url).await?;
        assert!(
            units
                .iter()
                .enumerate()
                .all(|(i, u)| u == &format!("ehash-t{i}")),
            "tranche units must be ehash-t{{i}} in order: {units:?}"
        );

        // Phase 1: Mine shares and get PAID quotes
        info!("Starting miner...");
        let mut miner = start_mujina(env.config(), &hpub, "activation-worker").await?;

        info!("Waiting for PAID quotes...");
        let quotes = wait_for_quotes(&mint_url, &wallet, 2, Duration::from_secs(120)).await?;
        info!("Got {} PAID quotes", quotes.len());
        assert!(quotes.iter().all(|q| units.contains(&q.unit)));

        miner.kill().await.ok();

        // Phase 2: one Active keyset per unit before the rotation.
        let pre_rotation = client.get_keysets_lifecycle().await?;
        let pre_active = active_by_unit(&pre_rotation, &units);
        info!("Pre-rotation active keysets: {:?}", pre_active);

        // Phase 3: Trigger keyset rotation via BOLT12 payment
        info!("Triggering keyset rotation via BOLT12...");
        let offer = get_bolt12_offer(&mint_url).await?;
        pay_bolt12_offer_via_cln(env.config(), &offer).await?;
        info!("BOLT12 payment sent — rotation triggered");

        // The whole cohort rotates and melts at once.
        for (unit, id) in &pre_active {
            info!("Waiting for {} keyset {} to reach 'melting'...", unit, id);
            wait_for_keyset_id_state(&mint_url, id, "melting", Duration::from_secs(60)).await?;
        }

        // Phase 4: each unit has exactly one new Active keyset.
        sleep(Duration::from_secs(3)).await;
        let post_rotation = client.get_keysets_lifecycle().await?;
        let post_active = active_by_unit(&post_rotation, &units);
        for unit in &units {
            assert_ne!(
                post_active[unit], pre_active[unit],
                "unit {unit} must have rotated to a new keyset"
            );
            let row = post_rotation
                .iter()
                .find(|k| k.keyset_id == post_active[unit])
                .unwrap();
            assert_eq!(
                format!("ehash-t{}", row.tranche_index),
                *unit,
                "lifecycle unit and tranche must agree"
            );
        }

        // Phase 5: pre-rotation quotes mint on the new active keyset of their unit.
        info!("Minting pre-rotation quotes after rotation...");
        let (store, total_minted) = mint_all_quotes(&mint_url, &wallet).await?;
        assert!(
            total_minted > 0,
            "Minting must succeed after keyset rotation"
        );
        info!(
            "Minted {} ehash across {} proofs after rotation",
            total_minted,
            store.proofs.len()
        );
        let new_ids: HashSet<&str> = post_active.values().map(String::as_str).collect();
        for p in &store.proofs {
            assert!(
                new_ids.contains(p.keyset_id.as_str()),
                "proof on {} is not on a new active keyset {:?}",
                p.keyset_id,
                new_ids
            );
        }

        // Nothing was signed on the rotated keysets, so they hold no signed
        // supply; the new keysets hold all of it.
        let after_mint = client.get_keysets_lifecycle().await?;
        let outstanding = |id: &str| {
            after_mint
                .iter()
                .find(|k| k.keyset_id == id)
                .and_then(|k| k.outstanding_ehash)
        };
        for id in pre_active.values() {
            assert_eq!(
                outstanding(id),
                Some(0),
                "rotated keyset {id} signed nothing"
            );
        }
        let new_supply: u64 = post_active.values().filter_map(|id| outstanding(id)).sum();
        assert_eq!(new_supply, total_minted);

        // Phase 6: /v1/keysets shows one active keyset per tranche unit, and
        // the legacy unit only as an expired tombstone.
        let cashu_resp: serde_json::Value = reqwest::Client::new()
            .get(format!("{}/v1/keysets", mint_url))
            .send()
            .await?
            .json()
            .await?;
        let listed = cashu_resp["keysets"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        for unit in &units {
            let active: Vec<&str> = listed
                .iter()
                .filter(|k| k["unit"] == unit.as_str() && k["active"] == true)
                .filter_map(|k| k["id"].as_str())
                .collect();
            assert_eq!(
                active,
                vec![post_active[unit].as_str()],
                "/v1/keysets must list exactly the new active keyset of {unit}"
            );
        }
        for k in listed
            .iter()
            .filter(|k| k["unit"] == "ehash" && k["active"] == true)
        {
            let expiry = k["final_expiry"].as_u64();
            assert!(
                expiry.is_some_and(|e| e < now),
                "an active legacy keyset must be the expired tombstone: {k}"
            );
        }

        info!(
            "Rotation verified: {} units, one new active keyset each",
            units.len()
        );

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
