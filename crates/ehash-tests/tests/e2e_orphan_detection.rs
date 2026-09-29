//! E2E test: Orphan/Reorg Detection — block found → Calculating → Orphaned →
//! bucketed into the next payout, and the payout ledger stays whole.
//!
//! On regtest nearly every share is a block, so the CPU miner is only run
//! until the block a phase needs is seen, and the coinbase maturity is set
//! well above the number of blocks the test finds. No payout happens until
//! the test generates the maturity blocks, so which payout pays the orphan
//! bucket is known: the first one.
//!
//! 1. Mine until shares are credited, then mint them (miner stopped): the
//!    tokens are on the Active cohort X.
//! 2. Mine until X rotates on block A. Invalidate A → X (and every keyset of
//!    A's descendants) is Orphaned and bucketed, holding the tokens' supply.
//! 3. Mine two more blocks on the new chain. Nothing is Melting yet.
//! 4. Generate the maturity blocks. Every in-chain block is paid. The first
//!    payout pays the whole bucket at the orphans' signed supply; every later
//!    one has no supply and carries its pool forward.
//! 5. Mint the later shares onto cohort Y, mine until Y rotates on block B and
//!    mature it. B's payout takes the carry-over and pays it out.
//!
//! Throughout, the mint's logged payouts must chain (each carry-in is the
//! previous carry-out, pools split into slices plus carry-over only) and
//! match the Melting keysets, which form one disjoint group per payout: no
//! keyset is paid twice and no sat is lost.
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_orphan_detection -- --nocapture --ignored

use std::collections::BTreeSet;
use std::time::Duration;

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
const TEST_TIMEOUT: Duration = Duration::from_secs(600);

/// Well above the blocks the test finds and generates before maturing, so no
/// payout happens early.
const MATURITY: u64 = 50;

/// E2E test: block orphaned → keyset bucketed into the next payout.
#[tokio::test]
#[ignore]
async fn test_orphan_detection_and_bucket_chaining() -> anyhow::Result<()> {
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

async fn run(env: &DevEnvironment, wallet: &ehash_cli::Wallet, hpub: &str) -> anyhow::Result<()> {
    let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
    let mint_log = env.config().logs_dir().join("ehash-mint.log");
    wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
    let mine_timeout = Duration::from_secs(300);

    // ── Phase 1: credit shares, then mint them onto cohort X ───────────────
    info!("Phase 1: mining until shares are credited...");
    mine_until(
        env,
        hpub,
        "orphan-worker-1",
        "a block with issuance",
        mine_timeout,
        |k| k.state == "calculating" && k.total_issued_ehash > 0,
    )
    .await?;
    let (store_x, minted) = mint_all_quotes(&mint_url, wallet).await?;
    anyhow::ensure!(minted > 0, "phase 1 shares left PAID quotes to mint");
    let x_keysets: BTreeSet<String> = store_x.proofs.iter().map(|p| p.keyset_id.clone()).collect();
    info!(minted, ?x_keysets, "Minted onto cohort X");

    // ── Phase 2: X rotates on block A; orphan A ─────────────────────────────
    info!("Phase 2: mining until cohort X rotates on block A...");
    let keyset_a = mine_until(
        env,
        hpub,
        "orphan-worker-2",
        "cohort X calculating",
        mine_timeout,
        |k| k.state == "calculating" && x_keysets.contains(&k.keyset_id),
    )
    .await?;
    anyhow::ensure!(
        payout_basis(&keyset_a) > 0,
        "keyset A holds the minted supply"
    );
    let block_a = display_block_hash(keyset_a.block_hash.as_deref().unwrap_or_default())?;
    info!(keyset_id = %keyset_a.keyset_id, block = %block_a, "Orphaning block A");

    invalidate_block(env.config(), &block_a).await?;
    wait_for_keyset_id_state(
        &mint_url,
        &keyset_a.keyset_id,
        "orphaned",
        Duration::from_secs(30),
    )
    .await?;
    // Let the mint orphan A's descendants too, then record the bucket.
    sleep(Duration::from_secs(3)).await;
    let keysets = lifecycle(&mint_url).await?;
    let orphaned: BTreeSet<String> = keysets
        .iter()
        .filter(|k| k.state == "orphaned")
        .map(|k| k.keyset_id.clone())
        .collect();
    anyhow::ensure!(
        x_keysets.is_subset(&orphaned),
        "all of cohort X {x_keysets:?} is orphaned with block A: {orphaned:?}"
    );
    info!(?orphaned, "Orphan bucket");

    // ── Phase 3: two blocks on the new chain ────────────────────────────────
    for i in 0..2 {
        let seen = non_active_keysets(&mint_url).await?;
        info!("Phase 3: mining block {} after the orphan...", i + 1);
        mine_until(
            env,
            hpub,
            &format!("orphan-worker-3{i}"),
            "a block with issuance after the orphan",
            mine_timeout,
            |k| {
                k.state == "calculating" && k.total_issued_ehash > 0 && !seen.contains(&k.keyset_id)
            },
        )
        .await?;
    }
    let keysets = lifecycle(&mint_url).await?;
    anyhow::ensure!(
        keysets.iter().all(|k| k.state != "melting"),
        "no payout may happen before the maturity blocks (maturity {MATURITY} too low?)"
    );

    // ── Phase 4: mature everything; the first payout pays the bucket ────────
    info!("Phase 4: maturing every found block...");
    mature_all(env, MATURITY as u32 + 10, Duration::from_secs(180)).await?;

    let ledger = read_payout_ledger(&mint_log, 0).await?;
    info!(?ledger, "Payout ledger after the orphan's payout");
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
        orphaned.is_subset(&bucket_ids),
        "the whole orphan bucket {orphaned:?} is paid by one payout: {bucket_ids:?}"
    );
    for id in &x_keysets {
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
        "Orphan bucket paid once; pools without supply carried forward"
    );

    // ── Phase 5: the next payout with supply pays the carry-over ────────────
    let offset = log_offset(&mint_log).await;
    let (store_y, minted) = mint_all_quotes(&mint_url, wallet).await?;
    anyhow::ensure!(minted > 0, "phase 2-3 shares left PAID quotes to mint");
    let y_keysets: BTreeSet<String> = store_y.proofs.iter().map(|p| p.keyset_id.clone()).collect();
    info!("Phase 5: mining until cohort Y rotates on block B...");
    let keyset_b = mine_until(
        env,
        hpub,
        "orphan-worker-5",
        "cohort Y calculating",
        mine_timeout,
        |k| k.state == "calculating" && y_keysets.contains(&k.keyset_id),
    )
    .await?;
    mature_all(env, MATURITY as u32 + 10, Duration::from_secs(180)).await?;

    let later = read_payout_ledger(&mint_log, offset).await?;
    let supply_payouts: Vec<_> = later.iter().filter(|r| r.pool_ehash > 0).collect();
    anyhow::ensure!(
        supply_payouts.len() == 1,
        "only B's payout has supply: {later:?}"
    );
    let carry_in = supply_payouts[0].carry_in.unwrap_or(0);
    anyhow::ensure!(
        carry_in >= carried,
        "B's payout took the carry-over ({carry_in} < {carried}): {later:?}"
    );

    let ledger = read_payout_ledger(&mint_log, 0).await?;
    assert_payout_ledger(&ledger)?;
    let keysets = lifecycle(&mint_url).await?;
    let groups = payout_groups(&keysets)?;
    assert_groups_match_ledger(&groups, &ledger)?;
    assert_slices_follow_supply(&groups)?;
    for id in &y_keysets {
        let k = keysets.iter().find(|k| &k.keyset_id == id).unwrap();
        anyhow::ensure!(
            k.state == "melting" && slice(k) > 0,
            "token keyset {id} was paid: {k:?}"
        );
    }

    info!(
        keyset_a = %keyset_a.keyset_id,
        keyset_b = %keyset_b.keyset_id,
        carried,
        carry_in,
        payouts = ledger.len(),
        "Orphan detection E2E verified"
    );
    Ok(())
}
