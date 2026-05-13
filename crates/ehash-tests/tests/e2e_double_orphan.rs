//! E2E test: Double-orphan bucket chaining.
//!
//! Extends `e2e_orphan_detection` from 1 orphan to 2 successive orphans.
//!
//! The bucket accumulation logic at
//! `crates/ehash-mint/src/keyset/manager.rs:425-429` iterates the orphan
//! bucket when transitioning to Melting.  This test verifies that ALL
//! accumulated orphaned keysets appear in `melt_info.bucketed_keysets`,
//! not just the most-recent one.
//!
//! Phases:
//! 1. Mine block A → keyset A (Calculating) → orphan it → keyset A (Orphaned)
//! 2. Mine block B → keyset B (Calculating) → orphan it → keyset B (Orphaned)
//! 3. Mine block C → keyset C (Calculating) → confirm (5 blocks)
//! 4. Assert keyset C melting and bucketed_keysets contains both A and B
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_double_orphan -- --nocapture --ignored

use std::time::Duration;

use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    get_best_block_hash, init_tracing, invalidate_block, start_mujina_cpu, test_wallet_with_hpub,
    wait_for_keyset_id_state, wait_for_keyset_state, wait_for_mint_api,
};
use tokio::time::sleep;
use tokio::time::timeout;
use tracing::{info, warn};

/// Timeout — 3 block-finds with CPU PoW needs more headroom than the single-block tests.
const TEST_TIMEOUT: Duration = Duration::from_secs(900);

/// E2E test: two successive orphans are both bucketed into the third confirmed block.
#[tokio::test]
#[ignore]
async fn test_double_orphan_bucket_chaining() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: double-orphan bucket chaining");

        let (_wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.solo_mode = true;
        config.mujina.threads = 4;
        config.ehash_mint.coinbase_maturity_blocks = Some(5);

        info!("Starting ehash-dev environment (solo mode)...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        // ── Phase 1: mine block A → keyset A enters Calculating ───────────────

        info!("Phase 1: starting mujina CPU miner (block A)...");
        let mut miner = match start_mujina_cpu(env.config(), &hpub, "double-orphan-worker").await {
            Ok(m) => m,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        sleep(Duration::from_secs(3)).await;
        info!("Generating kickstart block for miner...");
        if let Err(e) = env.generate_blocks(1).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for keyset A to reach 'calculating' (up to 300s)...");
        let keyset_a = match wait_for_keyset_state(
            &mint_url,
            "calculating",
            Duration::from_secs(300),
        )
        .await
        {
            Ok(k) => k,
            Err(e) => {
                warn!("Keyset A did not reach calculating: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Keyset A {} reached 'calculating'", keyset_a.keyset_id);

        let block_a_hash = match get_best_block_hash(env.config()).await {
            Ok(h) => h,
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Block A to orphan: {}", block_a_hash);

        // ── Phase 2: orphan block A → keyset A enters Orphaned ────────────────

        info!("Phase 2: orphaning block A...");
        if let Err(e) = invalidate_block(env.config(), &block_a_hash).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for keyset A to reach 'orphaned'...");
        match wait_for_keyset_id_state(
            &mint_url,
            &keyset_a.keyset_id,
            "orphaned",
            Duration::from_secs(30),
        )
        .await
        {
            Ok(_) => info!("Keyset A {} confirmed orphaned ✓", keyset_a.keyset_id),
            Err(e) => {
                warn!("Keyset A did not reach orphaned: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        }

        // ── Phase 3: mine block B → keyset B enters Calculating ───────────────
        //
        // The miner's channel vardiff is already adjusted from Phase 1.
        // Kickstart after the orphan so the miner gets a fresh mining.notify.

        info!("Phase 3: generating kickstart block after orphan A...");
        sleep(Duration::from_secs(2)).await;
        if let Err(e) = env.generate_blocks(1).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for keyset B to reach 'calculating' (up to 120s)...");
        let keyset_b = match wait_for_keyset_state(
            &mint_url,
            "calculating",
            Duration::from_secs(120),
        )
        .await
        {
            Ok(k) => k,
            Err(e) => {
                warn!("Keyset B did not reach calculating: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        assert_ne!(
            keyset_b.keyset_id, keyset_a.keyset_id,
            "Keyset B should be distinct from keyset A"
        );
        info!("Keyset B {} reached 'calculating'", keyset_b.keyset_id);

        let block_b_hash = match get_best_block_hash(env.config()).await {
            Ok(h) => h,
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Block B to orphan: {}", block_b_hash);

        // ── Phase 4: orphan block B → keyset B enters Orphaned ────────────────

        info!("Phase 4: orphaning block B...");
        if let Err(e) = invalidate_block(env.config(), &block_b_hash).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for keyset B to reach 'orphaned'...");
        match wait_for_keyset_id_state(
            &mint_url,
            &keyset_b.keyset_id,
            "orphaned",
            Duration::from_secs(30),
        )
        .await
        {
            Ok(_) => info!("Keyset B {} confirmed orphaned ✓", keyset_b.keyset_id),
            Err(e) => {
                warn!("Keyset B did not reach orphaned: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        }

        // ── Phase 5: mine block C → confirm → keyset C enters Melting ─────────

        info!("Phase 5: generating kickstart block after orphan B...");
        sleep(Duration::from_secs(2)).await;
        if let Err(e) = env.generate_blocks(1).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for keyset C to reach 'calculating' (up to 120s)...");
        let keyset_c = match wait_for_keyset_state(
            &mint_url,
            "calculating",
            Duration::from_secs(120),
        )
        .await
        {
            Ok(k) => k,
            Err(e) => {
                warn!("Keyset C did not reach calculating: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        assert_ne!(
            keyset_c.keyset_id, keyset_a.keyset_id,
            "Keyset C should be distinct from keyset A"
        );
        assert_ne!(
            keyset_c.keyset_id, keyset_b.keyset_id,
            "Keyset C should be distinct from keyset B"
        );
        info!("Keyset C {} reached 'calculating'", keyset_c.keyset_id);

        miner.kill().await.ok();

        // Generate blocks for coinbase maturity (maturity=5, generate 10 for margin).
        info!("Phase 5: generating 10 blocks for coinbase maturity...");
        if let Err(e) = env.generate_blocks(10).await {
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for keyset C ({}) to reach 'melting'...", keyset_c.keyset_id);
        let melting_c = match wait_for_keyset_id_state(
            &mint_url,
            &keyset_c.keyset_id,
            "melting",
            Duration::from_secs(60),
        )
        .await
        {
            Ok(k) => k,
            Err(e) => {
                warn!("Keyset C did not reach melting: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        };

        // ── Phase 6: assertions ───────────────────────────────────────────────

        assert_eq!(melting_c.state, "melting");

        let melt_info = melting_c
            .melt_info
            .as_ref()
            .expect("Melting keyset C must have melt_info");

        assert!(
            melt_info.available_sats > 0,
            "available_sats must be > 0 (coinbase reward)"
        );
        assert!(
            melt_info.bucketed_keysets.contains(&keyset_a.keyset_id),
            "Orphaned keyset A ({}) must be bucketed into keyset C's payout. \
             Got bucketed_keysets: {:?}",
            keyset_a.keyset_id,
            melt_info.bucketed_keysets,
        );
        assert!(
            melt_info.bucketed_keysets.contains(&keyset_b.keyset_id),
            "Orphaned keyset B ({}) must be bucketed into keyset C's payout. \
             Got bucketed_keysets: {:?}",
            keyset_b.keyset_id,
            melt_info.bucketed_keysets,
        );
        assert_eq!(
            melt_info.bucketed_keysets.len(),
            2,
            "Exactly 2 keysets (A and B) should be bucketed, got {:?}",
            melt_info.bucketed_keysets,
        );

        info!(
            "Double-orphan bucket chaining verified ✓ — keyset C ({}) in melting, \
             {} sats available, bucketed: {:?}",
            melting_c.keyset_id, melt_info.available_sats, melt_info.bucketed_keysets,
        );

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
