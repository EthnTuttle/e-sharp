//! E2E test: Keyset lifecycle transitions work after rotation (activate_keyset regression).
//!
//! This test validates the system behavior enabled by the `activate_keyset` fork:
//! after CDK's `rotate_keyset` deactivates previous keysets, our `activate_all_keysets`
//! re-enables them in SQL. This keeps the initialization path working (on restart,
//! `reload_keys_from_db` can select the correct keyset) and ensures the lifecycle
//! manager successfully transitions keysets through calculating → melting → expired.
//!
//! The test:
//! 1. Starts the environment and mines until tokens are issued
//! 2. Triggers rotation via BOLT12 (calls CDK rotate_keyset + our activate_all_keysets)
//! 3. Verifies the old keyset transitions to "melting" and each rotated tranche
//!    gets a new "active" keyset
//! 4. Verifies the pre-rotation quotes still mint on the (now melting) keyset
//!    they are bound to
//! 5. Checks the /v1/keysets endpoint reports correct active state
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_multi_keyset_activation -- --nocapture --ignored

use std::time::Duration;

use ehash_cli::MintClient;
use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    get_bolt12_offer, init_tracing, mint_all_quotes, pay_bolt12_offer_via_cln, start_mujina,
    test_wallet_with_hpub, wait_for_keyset_id_state, wait_for_keyset_matching, wait_for_mint_api,
    wait_for_quotes,
};
use tokio::time::{sleep, timeout};
use tracing::info;

const TEST_TIMEOUT: Duration = Duration::from_secs(300);

const CHECK_INTERVAL_SECS: u64 = 2;

#[tokio::test]
#[ignore]
async fn test_keyset_remains_signable_after_rotation() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: keyset remains signable after rotation");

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

        // Phase 1: Mine shares and get PAID quotes
        info!("Starting miner...");
        let mut miner = start_mujina(env.config(), &hpub, "activation-worker").await?;

        info!("Waiting for PAID quotes...");
        let quotes = wait_for_quotes(&mint_url, &wallet, 2, Duration::from_secs(120)).await?;
        info!("Got {} PAID quotes", quotes.len());

        miner.kill().await.ok();

        // Record the pre-rotation keyset state. No block has been found, so the
        // keyset credited with the issuance is still active.
        let issued_keyset = wait_for_keyset_matching(
            &mint_url,
            "an active keyset with issuance",
            Duration::from_secs(30),
            |k| k.state == "active" && k.total_issued_ehash > 0,
        )
        .await?;
        let pre_rotation_keysets = client.get_keysets_lifecycle().await?;
        let pre_keyset_id = issued_keyset.keyset_id.clone();
        info!(
            "Pre-rotation keyset: {} (tranche={}, issued={})",
            pre_keyset_id, issued_keyset.tranche_index, issued_keyset.total_issued_ehash
        );

        // Phase 2: Trigger keyset rotation via BOLT12 payment
        info!("Triggering keyset rotation via BOLT12...");
        let offer = get_bolt12_offer(&mint_url).await?;
        pay_bolt12_offer_via_cln(env.config(), &offer).await?;
        info!("BOLT12 payment sent — rotation triggered");

        // Wait for the old keyset to reach "melting"
        info!("Waiting for keyset {} to reach 'melting' state...", pre_keyset_id);
        wait_for_keyset_id_state(&mint_url, &pre_keyset_id, "melting", Duration::from_secs(60))
            .await?;
        info!("Keyset {} entered 'melting' state", pre_keyset_id);

        // Phase 3: Mint tokens AFTER rotation. The quotes are bound to the keyset
        // credited with their issuance, which is now melting — it must still sign
        // (activate_all_keysets keeps it CDK-active after rotate_keyset).
        info!("Minting pre-rotation quotes after rotation (bound, melting keyset)...");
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
        assert!(
            store.proofs.iter().any(|p| p.keyset_id == pre_keyset_id),
            "Pre-rotation quotes must mint on the keyset they are bound to"
        );

        // Phase 4: Verify lifecycle state. The LN payment melts the rotated
        // cohort immediately and gives every rotated tranche a fresh 'active'
        // keyset.
        sleep(Duration::from_secs(3)).await;
        let post_rotation_keysets = client.get_keysets_lifecycle().await?;
        let states: Vec<&str> = post_rotation_keysets.iter().map(|k| k.state.as_str()).collect();
        info!("Post-rotation keyset states: {:?}", states);

        let pre_ids: std::collections::HashSet<&str> = pre_rotation_keysets
            .iter()
            .map(|k| k.keyset_id.as_str())
            .collect();
        let pre_active: std::collections::HashSet<usize> = pre_rotation_keysets
            .iter()
            .filter(|k| k.state == "active")
            .map(|k| k.tranche_index)
            .collect();
        let new_active: std::collections::HashSet<usize> = post_rotation_keysets
            .iter()
            .filter(|k| k.state == "active" && !pre_ids.contains(k.keyset_id.as_str()))
            .map(|k| k.tranche_index)
            .collect();
        assert!(
            states.contains(&"melting"),
            "After rotation, old keyset should be in 'melting' state"
        );
        assert_eq!(
            new_active, pre_active,
            "Every rotated tranche should have a new 'active' keyset"
        );
        assert!(
            post_rotation_keysets.len() > pre_rotation_keysets.len(),
            "Rotation should have created new keysets (had {}, now {})",
            pre_rotation_keysets.len(),
            post_rotation_keysets.len()
        );

        // Phase 5: Verify the Cashu /v1/keysets endpoint shows at least one active keyset.
        // After rotation + activate_all_keysets, the system must remain functional.
        let http = reqwest::Client::new();
        let cashu_resp: serde_json::Value = http
            .get(format!("{}/v1/keysets", mint_url))
            .send()
            .await?
            .json()
            .await?;
        let active_count = cashu_resp["keysets"]
            .as_array()
            .unwrap_or(&vec![])
            .iter()
            .filter(|k| k["active"].as_bool() == Some(true))
            .count();
        assert!(
            active_count >= 1,
            "CDK /v1/keysets must report at least 1 active keyset after rotation — got {}",
            active_count
        );

        info!(
            "Lifecycle regression gate passed: old keyset {} in 'melting', new keysets active, {} CDK-active",
            pre_keyset_id, active_count
        );

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
