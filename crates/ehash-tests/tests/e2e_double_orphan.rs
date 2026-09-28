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
//! 4. Assert keyset C melting and bucketed_keysets contains both A and B,
//!    and that C's payout went to the claimants holding signed supply (the
//!    tokens minted between blocks B and C)
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_double_orphan -- --nocapture --ignored

use std::time::Duration;

use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    display_block_hash, init_tracing, invalidate_block, mint_all_quotes, payout_basis,
    start_mujina_cpu, test_wallet_with_hpub, wait_for_keyset_id_state, wait_for_keyset_matching,
    wait_for_mint_api,
};
use tokio::time::sleep;
use tokio::time::timeout;
use tracing::{info, warn};

/// Timeout — 3 block-finds with CPU PoW; each block can take up to 300s on a loaded machine.
const TEST_TIMEOUT: Duration = Duration::from_secs(1200);

/// E2E test: two successive orphans are both bucketed into the third confirmed block.
#[tokio::test]
#[ignore]
async fn test_double_orphan_bucket_chaining() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: double-orphan bucket chaining");

        let (wallet, hpub) = test_wallet_with_hpub();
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
        // Every tranche keyset rotates on a block, most with no issuance;
        // follow one credited with issuance, from a block not seen before.
        let seen = non_active_keysets(&mint_url).await?;
        let keyset_a = match wait_for_keyset_matching(
            &mint_url,
            "calculating keyset A with issuance",
            Duration::from_secs(300),
            |k| k.state == "calculating" && k.total_issued_ehash > 0 && !seen.contains(&k.keyset_id),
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

        // The block keyset A rotated on, not merely the current best block.
        let block_a_hash =
            display_block_hash(keyset_a.block_hash.as_deref().unwrap_or_default())?;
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
        // Kill and restart the miner so vardiff resets to baseline.  If we keep
        // the same miner, a fast block A (e.g. 18s) ratchets the share difficulty
        // up, making block B and C progressively harder (observed: B=187s, C>300s).
        // A fresh miner starts the vardiff negotiation from scratch each time.

        info!("Phase 3: restarting miner fresh (reset vardiff) for block B...");
        miner.kill().await.ok();
        miner = match start_mujina_cpu(env.config(), &hpub, "double-orphan-worker-b").await {
            Ok(m) => m,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };
        // 5s lets the new miner auth with the translator before the first notify.
        // A second kickstart 5s later guarantees the miner gets work even if the
        // first notify raced ahead of the auth handshake.
        sleep(Duration::from_secs(5)).await;
        info!("Generating kickstart block 1 after orphan A...");
        if let Err(e) = env.generate_blocks(1).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }
        sleep(Duration::from_secs(5)).await;
        info!("Generating kickstart block 2 after orphan A (backup notify)...");
        if let Err(e) = env.generate_blocks(1).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for keyset B to reach 'calculating' (up to 300s)...");
        // Every tranche keyset rotates on a block, most with no issuance;
        // follow one credited with issuance, from a block not seen before.
        let seen = non_active_keysets(&mint_url).await?;
        let keyset_b = match wait_for_keyset_matching(
            &mint_url,
            "calculating keyset B with issuance",
            Duration::from_secs(300),
            |k| k.state == "calculating" && k.total_issued_ehash > 0 && !seen.contains(&k.keyset_id),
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

        // Payouts go by signed supply, so mint the quotes now: they sign on the
        // keysets that replaced B's cohort, which C's block makes claimants.
        let (store, minted) = match mint_all_quotes(&mint_url, &wallet).await {
            Ok(r) => r,
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Minted {} ehash across {} proofs after block B", minted, store.proofs.len());
        assert!(minted > 0, "the shares of blocks A and B left PAID quotes to mint");

        // The block keyset B rotated on, not merely the current best block.
        let block_b_hash =
            display_block_hash(keyset_b.block_hash.as_deref().unwrap_or_default())?;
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

        info!("Phase 5: restarting miner fresh (reset vardiff) for block C...");
        miner.kill().await.ok();
        miner = match start_mujina_cpu(env.config(), &hpub, "double-orphan-worker-c").await {
            Ok(m) => m,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };
        sleep(Duration::from_secs(5)).await;
        info!("Generating kickstart block 1 after orphan B...");
        if let Err(e) = env.generate_blocks(1).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }
        sleep(Duration::from_secs(5)).await;
        info!("Generating kickstart block 2 after orphan B (backup notify)...");
        if let Err(e) = env.generate_blocks(1).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for keyset C to reach 'calculating' (up to 300s)...");
        // Every tranche keyset rotates on a block, most with no issuance;
        // follow one credited with issuance, from a block not seen before.
        let seen = non_active_keysets(&mint_url).await?;
        let keyset_c = match wait_for_keyset_matching(
            &mint_url,
            "calculating keyset C with issuance",
            Duration::from_secs(300),
            |k| k.state == "calculating" && k.total_issued_ehash > 0 && !seen.contains(&k.keyset_id),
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

        // Generate blocks for coinbase maturity (maturity=5, generate 7 for margin).
        // Generate one block at a time with 1.2s gaps: the JDC's min_interval=1s throttles
        // rapid batch generation, so batching 10 at once only yields ~3 chain tip updates.
        // Spacing them out ensures each block triggers its own JDC → mint ChainTipUpdate.
        info!("Phase 5: generating 7 maturity blocks (one per 1.2s)...");
        for i in 0..7u32 {
            if let Err(e) = env.generate_blocks(1).await {
                env.stop().await.ok();
                return Err(e);
            }
            if i < 6 {
                tokio::time::sleep(Duration::from_millis(1200)).await;
            }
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

        // One pool, split over the claimants' signed supply: a claimant has a
        // slice exactly when it holds supply, and our tokens are on claimants.
        let lifecycle = ehash_cli::MintClient::new(&mint_url)
            .get_keysets_lifecycle()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to query lifecycle: {}", e))?;
        let claimants: Vec<&ehash_cli::KeysetLifecycleInfo> = lifecycle
            .iter()
            .filter(|k| {
                k.keyset_id == melting_c.keyset_id
                    || melt_info.bucketed_keysets.contains(&k.keyset_id)
            })
            .collect();
        let mut pool = 0;
        for k in &claimants {
            let slice = k.melt_info.as_ref().map_or(0, |m| m.available_sats);
            pool += slice;
            assert_eq!(
                slice > 0,
                payout_basis(k) > 0,
                "claimant {} slice {} vs signed supply {}",
                k.keyset_id,
                slice,
                payout_basis(k)
            );
        }
        assert!(pool > 0, "the coinbase reward must be paid out to claimants");
        for p in &store.proofs {
            assert!(
                claimants.iter().any(|k| k.keyset_id == p.keyset_id),
                "proof keyset {} should be a claimant of C's payout",
                p.keyset_id
            );
        }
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
        // Every tranche keyset that rotated on an orphaned block is orphaned, so
        // the bucket holds all of them: every accumulated orphan, not just the
        // most recent round.
        let mut orphaned: Vec<String> = ehash_cli::MintClient::new(&mint_url)
            .get_keysets_lifecycle()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to query lifecycle: {}", e))?
            .into_iter()
            .filter(|k| k.state == "orphaned" || melt_info.bucketed_keysets.contains(&k.keyset_id))
            .map(|k| k.keyset_id)
            .collect();
        orphaned.sort();
        let mut bucketed = melt_info.bucketed_keysets.clone();
        bucketed.sort();
        assert_eq!(
            bucketed, orphaned,
            "keyset C's payout must bucket every orphaned keyset"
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

/// Ids of every keyset that has left Active.
async fn non_active_keysets(mint_url: &str) -> anyhow::Result<Vec<String>> {
    Ok(ehash_cli::MintClient::new(mint_url)
        .get_keysets_lifecycle()
        .await
        .map_err(|e| anyhow::anyhow!("Failed to query lifecycle: {}", e))?
        .into_iter()
        .filter(|k| k.state != "active")
        .map(|k| k.keyset_id)
        .collect())
}
