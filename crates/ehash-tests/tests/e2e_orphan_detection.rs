//! E2E test: Orphan/Reorg Detection — block found → Calculating → Orphaned → bucketed Melting.
//!
//! This test:
//! 1. Starts the dev stack in solo mode (no pool, no JDS)
//! 2. Runs mujina CPU miner → first block found → keyset A reaches "calculating"
//! 3. Invalidates (orphans) that block → keyset A transitions to "orphaned"
//! 4. Runs mujina again → second block found → keyset B reaches "calculating"
//! 5. Mines 102 blocks for coinbase maturity → keyset B reaches "melting"
//! 6. Asserts keyset A is bucketed into keyset B's melt_info.bucketed_keysets
//!    and that B's payout went to the claimants holding signed supply (the
//!    tokens minted between the two blocks)
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_orphan_detection -- --nocapture --ignored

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

/// Timeout for the entire test.
const TEST_TIMEOUT: Duration = Duration::from_secs(600);

/// E2E test: block orphaned → keyset bucketed into next confirmed block's payout.
#[tokio::test]
#[ignore]
async fn test_orphan_detection_and_bucket_chaining() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: orphan detection + bucket chaining");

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

        // ── Phase 1: mine first block → keyset A enters Calculating ──────────
        //
        // At regtest difficulty (minimum), the first share mujina submits meets
        // network difficulty → BlockFoundReport → keyset A: Active → Calculating.
        // By the time the mint has processed the report, Bitcoin Core has already
        // included the block in the chain, so get_best_block_hash() returns it.

        info!("Phase 1: starting mujina CPU miner (first block)...");
        let mut miner = match start_mujina_cpu(env.config(), &hpub, "orphan-worker").await {
            Ok(m) => m,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        // Give mujina time to authorize with the translator, then generate a kickstart block
        // so Bitcoin Core IPC sends a new SetNewPrevHash → JDC → translator → mining.notify.
        // The translator only notifies already-authorized miners; without a new block the
        // SetNewPrevHash that arrives before authorization is missed.
        sleep(Duration::from_secs(3)).await;
        info!("Generating kickstart block to deliver mining.notify to mujina...");
        if let Err(e) = env.generate_blocks(1).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        // 300s: vardiff starts tuned for 1 GH/s but mujina runs at ~20 MH/s.
        // After 2 vardiff cycles (~120s) difficulty drops enough for CPU mining.
        //
        // Every tranche keyset rotates on a block, most with no issuance; follow
        // one that was credited with issuance before its block.
        info!("Waiting for keyset A to reach 'calculating' (up to 300s)...");
        let keyset_a = match wait_for_keyset_matching(
            &mint_url,
            "a calculating keyset with issuance",
            Duration::from_secs(300),
            |k| k.state == "calculating" && k.total_issued_ehash > 0 && k.block_hash.is_some(),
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
        info!("Keyset A {} reached 'calculating'", keyset_a.keyset_id);

        // Payouts go by signed supply, so mint the quotes now: they sign on the
        // keysets that replaced A's cohort, which B's block (or the orphan
        // bucket) makes claimants of the next payout.
        let (store, minted) = match mint_all_quotes(&mint_url, &wallet).await {
            Ok(r) => r,
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Minted {} ehash across {} proofs after block A", minted, store.proofs.len());
        assert!(minted > 0, "the shares of block A left PAID quotes to mint");

        // The block that triggered keyset A's Calculating state (not merely the
        // best block, which the still-running miner may have moved past).
        // Miner is still running — DO NOT kill it yet. Keeping it alive means its
        // channel stays open with the already-adjusted vardiff difficulty. After
        // invalidateblock (below), JDC sends miner a new job on the same easy channel
        // so it finds keyset B's block quickly.
        let block_hash = display_block_hash(keyset_a.block_hash.as_deref().unwrap_or_default())?;
        info!("Block to orphan: {}", block_hash);

        // ── Phase 2: invalidate block → keyset A enters Orphaned ─────────────
        //
        // The mint's maintenance loop runs every 1s. After invalidateblock,
        // check_for_orphans() calls is_block_in_chain() which returns false
        // (getblockheader returns confirmations=-1) → mark_orphaned() called.
        //
        // Miner continues running. JDC receives the reverted chain's SetNewPrevHash
        // and sends a new job to the miner's still-open channel.

        info!("Phase 2: invalidating block to trigger orphan detection...");
        if let Err(e) = invalidate_block(env.config(), &block_hash).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for keyset A to reach 'orphaned'...");
        let orphaned_keyset = match wait_for_keyset_id_state(
            &mint_url,
            &keyset_a.keyset_id,
            "orphaned",
            Duration::from_secs(30),
        )
        .await
        {
            Ok(k) => k,
            Err(e) => {
                warn!("Keyset did not reach orphaned: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        assert_eq!(
            orphaned_keyset.keyset_id, keyset_a.keyset_id,
            "The orphaned keyset should be keyset A"
        );
        info!("Keyset A {} confirmed orphaned", keyset_a.keyset_id);

        // Keysets that rotated on A's block or its descendants are orphaned too;
        // keyset B must come from a block found after the orphan.
        let before_orphan: Vec<String> = ehash_cli::MintClient::new(&mint_url)
            .get_keysets_lifecycle()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to query lifecycle: {}", e))?
            .into_iter()
            .filter(|k| k.state != "active")
            .map(|k| k.keyset_id)
            .collect();

        // ── Phase 3: mine second block → keyset B enters Calculating ─────────
        //
        // Miner continues on its existing channel (vardiff already adjusted).
        // Generate a kickstart block after the orphan so the miner gets a new
        // mining.notify on the reverted chain.

        info!("Phase 3: generating kickstart block after orphan for the continuing miner...");
        sleep(Duration::from_secs(2)).await;
        if let Err(e) = env.generate_blocks(1).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        // Miner's channel has low difficulty from Phase 1 — keyset B should be found quickly.
        info!("Waiting for keyset B to reach 'calculating' (miner still running, up to 120s)...");
        let keyset_b = match wait_for_keyset_matching(
            &mint_url,
            "a calculating keyset with issuance, found after the orphan",
            Duration::from_secs(120),
            |k| {
                k.state == "calculating"
                    && k.total_issued_ehash > 0
                    && !before_orphan.contains(&k.keyset_id)
            },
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
            "Keyset B should be a different keyset from the orphaned keyset A"
        );
        info!("Keyset B {} reached 'calculating'", keyset_b.keyset_id);

        miner.kill().await.ok();

        // ── Phase 4: generate 102 blocks → keyset B reaches Melting ──────────
        //
        // transition_to_melting() (manager.rs:404-464) detects orphan_bucket
        // contains keyset A and includes it in bucketed_keysets when keyset B
        // reaches 100 confirmations.

        info!("Phase 4: generating 10 blocks for coinbase maturity (maturity=5)...");
        if let Err(e) = env.generate_blocks(10).await {
            warn!("Failed to generate blocks: {}", e);
            env.stop().await.ok();
            return Err(e);
        }

        // Wait specifically for keyset B to reach "melting" (not just any melting keyset).
        // Both keyset A and B transition to melting via bucket chaining; we verify B directly.
        info!("Waiting for keyset B ({}) to reach 'melting'...", keyset_b.keyset_id);
        let melting_keyset = match wait_for_keyset_id_state(
            &mint_url,
            &keyset_b.keyset_id,
            "melting",
            Duration::from_secs(60),
        )
        .await
        {
            Ok(k) => k,
            Err(e) => {
                warn!("Keyset B did not reach melting: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        };

        // ── Phase 5: assertions ───────────────────────────────────────────────

        assert_eq!(melting_keyset.state, "melting");

        let melt_info = melting_keyset
            .melt_info
            .as_ref()
            .expect("Melting keyset should have melt_info");

        assert!(
            melt_info.available_sats > 0,
            "available_sats should reflect coinbase reward (sats > 0)"
        );
        // One pool, split over the claimants' signed supply: a claimant has a
        // slice exactly when it holds supply, and our tokens are on claimants.
        let lifecycle = ehash_cli::MintClient::new(&mint_url)
            .get_keysets_lifecycle()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to query lifecycle: {}", e))?;
        let claimants: Vec<&ehash_cli::KeysetLifecycleInfo> = lifecycle
            .iter()
            .filter(|k| {
                k.keyset_id == melting_keyset.keyset_id
                    || melt_info.bucketed_keysets.contains(&k.keyset_id)
            })
            .collect();
        for k in &claimants {
            let slice = k.melt_info.as_ref().map_or(0, |m| m.available_sats);
            assert_eq!(
                slice > 0,
                payout_basis(k) > 0,
                "claimant {} slice {} vs signed supply {}",
                k.keyset_id,
                slice,
                payout_basis(k)
            );
        }
        for p in &store.proofs {
            assert!(
                claimants.iter().any(|k| k.keyset_id == p.keyset_id),
                "proof keyset {} should be a claimant of B's payout",
                p.keyset_id
            );
        }
        assert!(
            melt_info.bucketed_keysets.contains(&keyset_a.keyset_id),
            "Orphaned keyset A ({}) should be bucketed into keyset B's payout. Got: {:?}",
            keyset_a.keyset_id,
            melt_info.bucketed_keysets,
        );

        info!(
            "Orphan detection E2E verified — keyset B {} in melting, \
             {} sats available, ratio {}, bucketed keysets: {:?}",
            melting_keyset.keyset_id,
            melt_info.available_sats,
            melt_info.ehash_to_sat_ratio,
            melt_info.bucketed_keysets,
        );

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
