//! E2E test: Double-orphan bucket chaining.
//!
//! Extends `e2e_orphan_detection` from 1 orphan to 2 successive orphans: the
//! orphan bucket must accumulate every orphaned keyset until a payout finally
//! happens, and that payout pays all of them together, once.
//!
//! As in `e2e_orphan_detection`, the CPU miner only runs until the block a
//! phase needs is seen (on regtest nearly every share is a block), and the
//! coinbase maturity is well above the blocks the test finds, so no payout
//! happens before the test generates the maturity blocks.
//!
//! 1. Mine until shares are credited, mint them onto cohort X, mine until X
//!    rotates on block A, orphan A.
//! 2. Mine a block on the new chain (more credited shares), mint them onto
//!    cohort Y, mine until Y rotates on block B, orphan B.
//! 3. Mine a block C after both orphans. Nothing is Melting yet.
//! 4. Generate the maturity blocks. The first payout pays the whole bucket (A
//!    and B, both holding signed supply) in one group; later payouts have no
//!    supply and carry their pools forward.
//! 5. Mint the later shares onto cohort Z, mine until Z rotates on block D and
//!    mature it: D's payout takes the carry-over and pays it out.
//!
//! The mint's logged payouts must chain and match the Melting keysets, which
//! form one disjoint group per payout.
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_double_orphan -- --nocapture --ignored

use std::collections::BTreeSet;
use std::time::Duration;

use ehash_cli::KeysetLifecycleInfo;
use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    display_block_hash, init_tracing, invalidate_block, log_offset, mint_all_quotes, payout_basis,
    test_wallet_with_hpub, wait_for_keyset_id_state, wait_for_mint_api,
};
use ehash_tests::payouts::{
    assert_groups_match_ledger, assert_payout_ledger, assert_slices_follow_supply, lifecycle,
    mature_all, mine_until, non_active_keysets, payout_groups, read_payout_ledger, slice,
};
use tokio::time::sleep;
use tokio::time::timeout;
use tracing::info;

/// Timeout for the entire test.
const TEST_TIMEOUT: Duration = Duration::from_secs(900);

/// Well above the blocks the test finds and generates before maturing, so no
/// payout happens early.
const MATURITY: u64 = 60;

const MINE_TIMEOUT: Duration = Duration::from_secs(300);

/// E2E test: two successive orphans are both bucketed into the next payout.
#[tokio::test]
#[ignore]
async fn test_double_orphan_bucket_chaining() -> anyhow::Result<()> {
    init_tracing();

    let (wallet, hpub) = test_wallet_with_hpub();
    let mut config = DevConfig::default();
    config.ehash_mint.enabled = true;
    config.solo_mode = true;
    config.mujina.threads = 4;
    config.ehash_mint.coinbase_maturity_blocks = Some(MATURITY);

    let mut env = DevEnvironment::new(config);
    env.start().await?;
    let result = timeout(TEST_TIMEOUT, run(&env, &wallet, &hpub))
        .await
        .unwrap_or_else(|_| {
            Err(anyhow::anyhow!(
                "Test timed out after {}s",
                TEST_TIMEOUT.as_secs()
            ))
        });
    env.stop().await.ok();
    result
}

/// Mint every PAID quote (miner stopped, so the Active cohort is stable),
/// mine until that cohort rotates on a block, and orphan the block.
///
/// Returns the orphaned keyset holding the minted supply and the ids of the
/// cohort the tokens are on.
async fn mint_rotate_and_orphan(
    env: &DevEnvironment,
    wallet: &ehash_cli::Wallet,
    hpub: &str,
    name: &str,
) -> anyhow::Result<(KeysetLifecycleInfo, BTreeSet<String>)> {
    let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
    let (store, minted) = mint_all_quotes(&mint_url, wallet).await?;
    anyhow::ensure!(
        minted > 0,
        "credited shares left PAID quotes to mint before block {name}"
    );
    let cohort: BTreeSet<String> = store.proofs.iter().map(|p| p.keyset_id.clone()).collect();
    info!(minted, ?cohort, "Minted before block {}", name);

    let keyset = mine_until(
        env,
        hpub,
        &format!("double-orphan-{name}"),
        &format!("the minted cohort calculating on block {name}"),
        MINE_TIMEOUT,
        |k| k.state == "calculating" && cohort.contains(&k.keyset_id),
    )
    .await?;
    anyhow::ensure!(
        payout_basis(&keyset) > 0,
        "keyset {name} holds the minted supply"
    );
    let block = display_block_hash(keyset.block_hash.as_deref().unwrap_or_default())?;
    info!(keyset_id = %keyset.keyset_id, %block, "Orphaning block {}", name);

    invalidate_block(env.config(), &block).await?;
    wait_for_keyset_id_state(
        &mint_url,
        &keyset.keyset_id,
        "orphaned",
        Duration::from_secs(30),
    )
    .await?;
    Ok((keyset, cohort))
}

/// Mine one block on the current chain that credited shares.
async fn mine_new_block(env: &DevEnvironment, hpub: &str, name: &str) -> anyhow::Result<()> {
    let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
    let seen = non_active_keysets(&mint_url).await?;
    mine_until(
        env,
        hpub,
        &format!("double-orphan-{name}"),
        &format!("new block {name} with issuance"),
        MINE_TIMEOUT,
        |k| k.state == "calculating" && k.total_issued_ehash > 0 && !seen.contains(&k.keyset_id),
    )
    .await?;
    Ok(())
}

async fn run(env: &DevEnvironment, wallet: &ehash_cli::Wallet, hpub: &str) -> anyhow::Result<()> {
    let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
    let mint_log = env.config().logs_dir().join("ehash-mint.log");
    wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

    // ── Phase 1: orphan A (cohort X, with supply) ───────────────────────────
    info!("Phase 1: crediting shares, then orphaning block A...");
    mine_new_block(env, hpub, "p1").await?;
    let (keyset_a, cohort_x) = mint_rotate_and_orphan(env, wallet, hpub, "A").await?;

    // ── Phase 2: orphan B (cohort Y, with supply) ───────────────────────────
    info!("Phase 2: mining on the new chain, then orphaning block B...");
    mine_new_block(env, hpub, "p2").await?;
    let (keyset_b, cohort_y) = mint_rotate_and_orphan(env, wallet, hpub, "B").await?;
    anyhow::ensure!(
        keyset_a.keyset_id != keyset_b.keyset_id,
        "A and B are distinct keysets"
    );

    // ── Phase 3: block C after both orphans ─────────────────────────────────
    info!("Phase 3: mining block C after both orphans...");
    mine_new_block(env, hpub, "C").await?;
    // Let the mint orphan any block that extended an orphaned tip.
    sleep(Duration::from_secs(3)).await;
    let keysets = lifecycle(&mint_url).await?;
    anyhow::ensure!(
        keysets.iter().all(|k| k.state != "melting"),
        "no payout may happen before the maturity blocks (maturity {MATURITY} too low?)"
    );
    let orphaned: BTreeSet<String> = keysets
        .iter()
        .filter(|k| k.state == "orphaned")
        .map(|k| k.keyset_id.clone())
        .collect();
    anyhow::ensure!(
        cohort_x.is_subset(&orphaned) && cohort_y.is_subset(&orphaned),
        "cohorts X {cohort_x:?} and Y {cohort_y:?} wait in the bucket: {orphaned:?}"
    );
    info!(?orphaned, "Accumulated orphan bucket");

    // ── Phase 4: mature everything; the first payout pays the bucket ────────
    info!("Phase 4: maturing every found block...");
    mature_all(env, MATURITY as u32 + 10, Duration::from_secs(240)).await?;

    let ledger = read_payout_ledger(&mint_log, 0).await?;
    info!(?ledger, "Payout ledger after the bucket's payout");
    assert_payout_ledger(&ledger)?;
    let keysets = lifecycle(&mint_url).await?;
    let groups = payout_groups(&keysets)?;
    assert_groups_match_ledger(&groups, &ledger)?;
    assert_slices_follow_supply(&groups)?;

    anyhow::ensure!(
        ledger.len() >= 2,
        "several in-chain blocks were paid: {ledger:?}"
    );
    anyhow::ensure!(
        ledger[0].pool_ehash > 0 && ledger[1..].iter().all(|r| r.pool_ehash == 0),
        "only the first payout, the one that took the bucket, has supply: {ledger:?}"
    );
    let bucket_group = groups
        .iter()
        .find(|g| g.iter().any(|k| k.keyset_id == keyset_a.keyset_id))
        .ok_or_else(|| anyhow::anyhow!("orphaned keyset A was never paid"))?;
    let bucket_ids: BTreeSet<String> = bucket_group.iter().map(|k| k.keyset_id.clone()).collect();
    anyhow::ensure!(
        bucket_ids.contains(&keyset_b.keyset_id),
        "orphans A and B are paid by the same payout: {bucket_ids:?}"
    );
    anyhow::ensure!(
        orphaned.is_subset(&bucket_ids),
        "every accumulated orphan {orphaned:?} is paid by that payout: {bucket_ids:?}"
    );
    for id in cohort_x.iter().chain(&cohort_y) {
        let k = bucket_group.iter().find(|k| &k.keyset_id == id).unwrap();
        anyhow::ensure!(slice(k) > 0, "orphaned token keyset {id} got no slice");
    }
    let carried = ledger.last().unwrap().carried_out;
    anyhow::ensure!(
        carried > 0,
        "the supply-less payouts carried their pools: {ledger:?}"
    );
    info!(
        carried,
        "Accumulated bucket paid once; pools without supply carried forward"
    );

    // ── Phase 5: the next payout with supply pays the carry-over ────────────
    let offset = log_offset(&mint_log).await;
    let (store_z, minted) = mint_all_quotes(&mint_url, wallet).await?;
    anyhow::ensure!(minted > 0, "block C's shares left PAID quotes to mint");
    let cohort_z: BTreeSet<String> = store_z.proofs.iter().map(|p| p.keyset_id.clone()).collect();
    info!("Phase 5: mining until cohort Z rotates on block D...");
    let keyset_d = mine_until(
        env,
        hpub,
        "double-orphan-D",
        "cohort Z calculating",
        MINE_TIMEOUT,
        |k| k.state == "calculating" && cohort_z.contains(&k.keyset_id),
    )
    .await?;
    mature_all(env, MATURITY as u32 + 10, Duration::from_secs(240)).await?;

    let later = read_payout_ledger(&mint_log, offset).await?;
    let supply_payouts: Vec<_> = later.iter().filter(|r| r.pool_ehash > 0).collect();
    anyhow::ensure!(
        supply_payouts.len() == 1,
        "only D's payout has supply: {later:?}"
    );
    let carry_in = supply_payouts[0].carry_in.unwrap_or(0);
    anyhow::ensure!(
        carry_in >= carried,
        "D's payout took the carry-over ({carry_in} < {carried}): {later:?}"
    );

    let ledger = read_payout_ledger(&mint_log, 0).await?;
    assert_payout_ledger(&ledger)?;
    let keysets = lifecycle(&mint_url).await?;
    let groups = payout_groups(&keysets)?;
    assert_groups_match_ledger(&groups, &ledger)?;
    assert_slices_follow_supply(&groups)?;
    for id in &cohort_z {
        let k = keysets.iter().find(|k| &k.keyset_id == id).unwrap();
        anyhow::ensure!(
            k.state == "melting" && slice(k) > 0,
            "token keyset {id} was paid: {k:?}"
        );
    }

    info!(
        keyset_a = %keyset_a.keyset_id,
        keyset_b = %keyset_b.keyset_id,
        keyset_d = %keyset_d.keyset_id,
        carried,
        carry_in,
        payouts = ledger.len(),
        "Double-orphan bucket chaining verified"
    );
    Ok(())
}
