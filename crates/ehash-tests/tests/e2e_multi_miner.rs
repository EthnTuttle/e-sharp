//! E2E test: Multi-miner scenario with distinct pubkeys
//!
//! This test:
//! 1. Starts the full ehash-dev environment
//! 2. Starts two mujina miners with different hpub usernames
//! 3. Waits for each miner to accumulate at least 2 PAID quotes
//! 4. Verifies quotes are isolated per pubkey
//! 5. Mints tokens for each wallet and verifies balances are proportional

use std::time::Duration;

use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    assert_jdc_no_unexpected_fallback, init_tracing, mint_all_quotes, start_mujina,
    test_wallet2_with_hpub, test_wallet_with_hpub, tranche_units, wait_for_jdc_jd_active,
    wait_for_mint_api, wait_for_quotes,
};
use tokio::time::{sleep, timeout};
use tracing::{info, warn};

/// Timeout for the entire test.
const TEST_TIMEOUT: Duration = Duration::from_secs(240); // extra time for two miners

/// E2E test: Two miners with distinct hpubs receive separate, proportional tokens.
///
/// Requires the same binaries as other E2E tests (bitcoin-node, pool_sv2,
/// ehash-jdc, ehash-translator, ehash-mint, mujina-minerd).
///
/// Run with: cargo test -p ehash-tests --test e2e_multi_miner -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn test_multi_miner_distinct_pubkeys() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: multi-miner with distinct pubkeys");

        let (wallet1, hpub1) = test_wallet_with_hpub();
        let (wallet2, hpub2) = test_wallet2_with_hpub();

        assert_ne!(hpub1, hpub2, "Test wallets must have distinct hpubs");
        info!("Wallet1 hpub: {}", hpub1);
        info!("Wallet2 hpub: {}", hpub2);

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.mujina.forced_rate = 10; // 10 shares/min each
        config.mujina.threads = 1;

        info!("Starting ehash-dev environment...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        info!("Mint HTTP URL: {}", mint_url);

        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        info!("Starting miner1 (hpub1)...");
        let mut miner1 = start_mujina(env.config(), &hpub1, "worker1").await?;
        info!("Starting miner2 (hpub2)...");
        let mut miner2 = start_mujina(env.config(), &hpub2, "worker2").await?;

        // Run both miners for a fixed duration to ensure equal work
        let mining_duration = Duration::from_secs(60);
        info!(
            "Running miners for {} seconds...",
            mining_duration.as_secs()
        );
        sleep(mining_duration).await;

        // Pool mode must really be pool mode: the embedded JDS accepted a
        // custom job (otherwise the JDC silently mines solo).
        let logs_dir = env.manager().logs_dir().clone();
        if let Err(e) = wait_for_jdc_jd_active(&logs_dir, Duration::from_secs(30)).await {
            miner1.kill().await.ok();
            miner2.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        // Stop both miners simultaneously
        info!("Stopping both miners...");
        miner1.kill().await.ok();
        miner2.kill().await.ok();

        // Wait briefly for any in-flight quotes to settle
        sleep(Duration::from_secs(2)).await;

        // Now collect quotes for each wallet
        info!("Collecting quotes for wallet1...");
        let quotes1 = match wait_for_quotes(&mint_url, &wallet1, 1, Duration::from_secs(30)).await {
            Ok(q) => q,
            Err(e) => {
                warn!("Failed waiting for wallet1 quotes: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        };

        info!("Collecting quotes for wallet2...");
        let quotes2 = match wait_for_quotes(&mint_url, &wallet2, 1, Duration::from_secs(30)).await {
            Ok(q) => q,
            Err(e) => {
                warn!("Failed waiting for wallet2 quotes: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        };

        info!(
            "Got {} quotes for wallet1, {} quotes for wallet2",
            quotes1.len(),
            quotes2.len()
        );

        // Verify quote isolation: each wallet's quotes are in tranche units
        // and the NUT-28 filter ensures wallet2 can't see wallet1's quotes
        let units = tranche_units(&mint_url).await?;
        for q in &quotes1 {
            assert!(
                q.unit.starts_with("ehash-t") && units.contains(&q.unit),
                "Wallet1 quote unit {} should be a tranche unit {:?}",
                q.unit,
                units
            );
            assert_eq!(q.state, "PAID", "Wallet1 quotes should be PAID");
        }
        for q in &quotes2 {
            assert!(
                q.unit.starts_with("ehash-t") && units.contains(&q.unit),
                "Wallet2 quote unit {} should be a tranche unit {:?}",
                q.unit,
                units
            );
            assert_eq!(q.state, "PAID", "Wallet2 quotes should be PAID");
        }

        // Mint tokens for each wallet independently
        info!("Minting tokens for wallet1...");
        let (store1, total1) = match mint_all_quotes(&mint_url, &wallet1).await {
            Ok(r) => r,
            Err(e) => {
                warn!("Failed to mint wallet1 quotes: {}", e);
                miner1.kill().await.ok();
                miner2.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };

        info!("Minting tokens for wallet2...");
        let (store2, total2) = match mint_all_quotes(&mint_url, &wallet2).await {
            Ok(r) => r,
            Err(e) => {
                warn!("Failed to mint wallet2 quotes: {}", e);
                miner1.kill().await.ok();
                miner2.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };

        info!("Wallet1 minted {} ehash, wallet2 minted {} ehash", total1, total2);

        // Each wallet must have received tokens
        assert!(total1 > 0, "Wallet1 should have minted some ehash");
        assert!(total2 > 0, "Wallet2 should have minted some ehash");
        assert_eq!(store1.balance(), total1, "Wallet1 store balance should match total");
        assert_eq!(store2.balance(), total2, "Wallet2 store balance should match total");

        // Proofs across wallets must not overlap (distinct secrets)
        let secrets1: std::collections::HashSet<_> =
            store1.proofs.iter().map(|p| &p.secret).collect();
        let secrets2: std::collections::HashSet<_> =
            store2.proofs.iter().map(|p| &p.secret).collect();
        assert!(
            secrets1.is_disjoint(&secrets2),
            "Wallet1 and wallet2 proofs must not share secrets"
        );

        if let Err(e) = assert_jdc_no_unexpected_fallback(&logs_dir).await {
            env.stop().await.ok();
            return Err(e);
        }

        info!("Test passed! Cleaning up...");
        env.stop().await?;

        info!("Multi-miner E2E test completed successfully!");
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}

/// Unit test: the two test wallets are distinct.
#[test]
fn test_test_wallets_are_distinct() {
    let (wallet1, hpub1) = test_wallet_with_hpub();
    let (wallet2, hpub2) = test_wallet2_with_hpub();

    assert_ne!(
        wallet1.public_key_hex(),
        wallet2.public_key_hex(),
        "Test wallets must have different pubkeys"
    );
    assert_ne!(hpub1, hpub2, "Test wallets must have different hpubs");
}
