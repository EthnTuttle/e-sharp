//! E2E test: Solo mining — block found → Calculating → Melting.
//!
//! This test:
//! 1. Starts the dev stack in solo mode (no pool, no JDS)
//! 2. Runs mujina with CPU PoW (no forced rate) so it finds a real block
//! 3. Waits for shares → PAID quotes → mints tokens
//! 4. Waits for JDC to send BlockFoundReport → mint reaches "calculating" state
//! 5. Mines 10 blocks for coinbase maturity (maturity set to 5) → ChainTipUpdates trigger → "melting"
//! 6. Asserts melt_info is present with positive available_sats, paid on the
//!    signed supply of the keyset holding our proofs
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_solo_mining -- --nocapture --ignored

use std::time::Duration;

use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    init_tracing, mint_all_quotes, start_mujina_cpu, test_wallet_with_hpub,
    wait_for_keyset_id_state, wait_for_mint_api, wait_for_proof_keyset_state, wait_for_quotes,
};
use tokio::time::sleep;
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
        // Use 4 CPU threads for reliable block discovery.
        // Channel difficulty (~2^28 hashes) at ~5 MH/s per thread = ~13s expected,
        // well within the 120s timeout even accounting for variance.
        config.mujina.threads = 4;
        // No forced_rate — real PoW needed to find a block
        // Use reduced maturity so the keyset reaches Melting without needing 100
        // ChainTipUpdates (batch block generation only produces ~30-55 updates).
        // Set maturity to 5 so the keyset reaches Melting quickly.
        // Batch-generated blocks produce ~1 ChainTipUpdate each via JDC IPC; 5 is
        // easily satisfied without needing a precise count.
        config.ehash_mint.coinbase_maturity_blocks = Some(5);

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

        // The translator only sends mining.notify to authorized miners when a NEW
        // SetNewPrevHash arrives. If the SetNewPrevHash from JDC arrived before mujina
        // completed mining.authorize, mujina missed the job. Generate one kickstart block
        // after giving mujina time to authorize — this produces a new SetNewPrevHash
        // which the translator forwards to the now-authorized mujina.
        sleep(Duration::from_secs(3)).await;
        info!("Generating kickstart block to trigger mining.notify to mujina...");
        if let Err(e) = env.generate_blocks(1).await {
            warn!("Failed to generate kickstart block: {}", e);
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        // The translator is configured with min_individual_miner_hashrate=10 MH/s in solo
        // mode, so the JDC sets an initial share difficulty matching ~5s per share at 20 MH/s.
        // At regtest difficulty=1 every share meeting the JDC target is also a valid block.
        info!("Waiting for at least 1 PAID quote (up to 300s)...");
        let quotes =
            match wait_for_quotes(&mint_url, &wallet, 1, Duration::from_secs(300)).await {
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
        // Every tranche keyset rotates on the block; wait for one our proofs are on.
        info!("Waiting for our proofs' keyset to reach 'calculating' (BlockFoundReport)...");
        let calculating_keyset = match wait_for_proof_keyset_state(
            &mint_url,
            &store,
            "calculating",
            Duration::from_secs(120),
        )
        .await
        {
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
        // Generate 10 blocks to reach coinbase maturity (maturity=5).
        // Batch block generation propagates as ChainTipUpdates through JDC IPC;
        // even with some batching, 10 blocks reliably produces ≥5 updates.
        info!("Mining 10 blocks for coinbase maturity (maturity=5)...");
        match env.generate_blocks(10).await {
            Ok(()) => info!("10 blocks mined"),
            Err(e) => {
                warn!("Failed to generate blocks: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        }

        info!("Waiting for keyset to reach 'melting' state...");
        let melting_keyset = match wait_for_keyset_id_state(
            &mint_url,
            &calculating_keyset.keyset_id,
            "melting",
            Duration::from_secs(60),
        )
        .await
        {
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
        // Our tokens were signed on this keyset, so its signed supply (the
        // payout basis) covers them and its slice and ratio are non-zero.
        let on_keyset: u64 = store
            .proofs
            .iter()
            .filter(|p| p.keyset_id == melting_keyset.keyset_id)
            .map(|p| p.amount)
            .sum();
        assert_eq!(
            melting_keyset.outstanding_ehash,
            Some(on_keyset),
            "the proofs' keyset's signed supply should be exactly our proofs"
        );
        assert!(
            melt_info.ehash_to_sat_ratio > 0.0,
            "ehash_to_sat_ratio should be positive for the keyset holding our proofs"
        );

        info!(
            "Solo mining E2E verified — keyset {} in melting state, {} sats available",
            melting_keyset.keyset_id, melt_info.available_sats
        );

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
