//! E2E test: Solo mining — block found → Calculating → Melting.
//!
//! This test:
//! 1. Starts the dev stack in solo mode (no pool, no JDS)
//! 2. Runs mujina with CPU PoW (no forced rate) so it finds a real block
//! 3. Waits for shares → PAID quotes → mints tokens
//! 4. Waits for JDC to send BlockFoundReport → mint reaches "calculating" state
//! 5. Mines 102 blocks for coinbase maturity → ChainTipUpdates trigger → "melting"
//! 6. Asserts melt_info is present with positive available_sats and ratio
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_solo_mining -- --nocapture --ignored

use std::time::Duration;

use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    init_tracing, mint_all_quotes, start_mujina_cpu, test_wallet_with_hpub, wait_for_keyset_state,
    wait_for_mint_api, wait_for_quotes,
};
use tokio::time::timeout;
use tracing::{info, warn};

/// Timeout for the entire test.
const TEST_TIMEOUT: Duration = Duration::from_secs(600);

/// E2E test: solo mining finds a block → keyset lifecycle coinbase path.
#[tokio::test]
#[ignore]
async fn test_solo_mining_block_found_to_melting() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: solo mining block found → melting");

        let (wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.solo_mode = true;
        // CPU PoW — 1 thread is enough at regtest difficulty
        config.mujina.threads = 1;
        // No forced_rate — real PoW needed to find a block

        info!("Starting ehash-dev environment (solo mode, no pool, no JDS)...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        info!("Mint HTTP URL: {}", mint_url);

        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        // Phase 1: Mine shares for PAID quotes and mint tokens
        info!("Starting mujina CPU miner...");
        let mut miner = match start_mujina_cpu(env.config(), &hpub, "solo-worker").await {
            Ok(m) => m,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        info!("Waiting for at least 1 PAID quote...");
        let quotes =
            match wait_for_quotes(&mint_url, &wallet, 1, Duration::from_secs(120)).await {
                Ok(q) => q,
                Err(e) => {
                    warn!("Failed to get quotes: {}", e);
                    miner.kill().await.ok();
                    env.stop().await.ok();
                    return Err(e);
                }
            };
        info!("Got {} PAID quote(s)", quotes.len());

        info!("Minting tokens from PAID quotes...");
        let (store, total_minted) = match mint_all_quotes(&mint_url, &wallet).await {
            Ok(r) => r,
            Err(e) => {
                warn!("Failed to mint quotes: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Minted {} ehash across {} proofs", total_minted, store.proofs.len());
        assert!(total_minted > 0, "Should have minted at least some ehash");

        // Phase 2: Wait for BlockFoundReport → "calculating"
        // mujina's CPU PoW finds a regtest block quickly (difficulty = 1)
        info!("Waiting for keyset to reach 'calculating' state (BlockFoundReport)...");
        let calculating_keyset =
            match wait_for_keyset_state(&mint_url, "calculating", Duration::from_secs(120)).await {
                Ok(k) => k,
                Err(e) => {
                    warn!("Keyset did not reach calculating: {}", e);
                    miner.kill().await.ok();
                    env.stop().await.ok();
                    return Err(e);
                }
            };
        info!("Keyset {} reached 'calculating'", calculating_keyset.keyset_id);

        miner.kill().await.ok();

        // Phase 3: Mine 102 blocks for coinbase maturity → ChainTipUpdates → "melting"
        info!("Mining 102 blocks for coinbase maturity...");
        match env.generate_blocks(102).await {
            Ok(()) => info!("102 blocks mined"),
            Err(e) => {
                warn!("Failed to generate blocks: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        }

        info!("Waiting for keyset to reach 'melting' state...");
        let melting_keyset =
            match wait_for_keyset_state(&mint_url, "melting", Duration::from_secs(60)).await {
                Ok(k) => k,
                Err(e) => {
                    warn!("Keyset did not reach melting: {}", e);
                    env.stop().await.ok();
                    return Err(e);
                }
            };
        info!(
            "Keyset {} reached 'melting'",
            melting_keyset.keyset_id
        );

        // Phase 4: Assertions
        assert_eq!(
            melting_keyset.keyset_id, calculating_keyset.keyset_id,
            "Same keyset should progress from calculating to melting"
        );
        assert_eq!(melting_keyset.state, "melting");
        assert!(
            total_minted > 0,
            "Should have minted tokens before block found"
        );

        let melt_info = melting_keyset
            .melt_info
            .as_ref()
            .expect("Melting keyset should have melt_info");
        assert!(
            melt_info.available_sats > 0,
            "available_sats should be positive (coinbase reward)"
        );
        assert!(
            melt_info.ehash_to_sat_ratio > 0.0,
            "ehash_to_sat_ratio should be positive"
        );

        info!(
            "Solo mining E2E verified — keyset {} in melting state, {} sats available, ratio {}",
            melting_keyset.keyset_id, melt_info.available_sats, melt_info.ehash_to_sat_ratio
        );

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
