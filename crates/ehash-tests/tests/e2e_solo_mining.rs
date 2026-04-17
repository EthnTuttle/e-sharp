//! E2E test: Solo mining — block found → Calculating → Melting.
//!
//! This test:
//! 1. Starts the dev stack in solo mode (no pool, no JDS)
//! 2. Runs mujina with CPU PoW (no forced rate) so it finds a real block
//! 3. Waits for shares → PAID quotes → mints tokens
//! 4. Waits for JDC to send BlockFoundReport → mint reaches "calculating" state
//! 5. Mines 10 blocks for coinbase maturity (maturity set to 5) → ChainTipUpdates trigger → "melting"
//! 6. Asserts melt_info is present with positive available_sats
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

        // vardiff starts hard (tuned for 1 GH/s nominal, but mujina is ~20 MH/s).
        // After 2 vardiff cycles (~120s), target drops to ≈2^30 → ~50s expected at 20 MH/s.
        // Allow 300s so vardiff has time to adjust difficulty low enough for the CPU miner.
        info!("Waiting for at least 1 PAID quote (up to 300s to allow vardiff adjustment)...");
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
        // Note: ehash_to_sat_ratio may be 0 here. At regtest difficulty every share is
        // immediately BlockFound, so handle_block_found() races with record_issued().
        // If handle_block_found wins, the Calculating keyset has total_issued_ehash=0
        // and ratio=0. In production many shares precede a block, giving ratio>0.
        // The ratio calculation is covered by unit tests in keyset/config.rs.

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
