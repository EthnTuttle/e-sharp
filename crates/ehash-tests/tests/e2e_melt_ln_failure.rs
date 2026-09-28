//! E2E test: a melt whose Lightning payout fails must not burn the proofs.
//!
//! Regression test for C3: the ehash melt processor used to report every
//! melt as paid, so CDK marked the proofs spent even when the Lightning
//! payment failed.
//!
//! Phases:
//! 1. Mine → mint → BOLT12 rotation → melting (mirrors e2e_melt_flow), but
//!    without opening the LND channel, so LDK has no route to the payee.
//! 2. Melt against an LND invoice. The payout fails; the melt must not be
//!    PAID and the keyset's remaining_sats must be unchanged.
//! 3. Open the LND channel and melt the *same* proofs against a fresh
//!    invoice. It must succeed, proving the proofs were returned.
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_melt_ln_failure -- --nocapture --ignored

use std::time::Duration;

use ehash_cli::{select_proofs_for_amount, stored_proof_to_melt, MintClient, Wallet};
use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_dev::services::cln::ClnService;
use ehash_tests::helpers::{
    create_lnd_invoice, get_bolt12_offer, init_tracing, largest_proof_keyset, mint_all_quotes,
    start_mujina, test_wallet_with_hpub, wait_for_keyset_id_state, wait_for_mint_api,
    wait_for_quotes,
};
use tokio::time::timeout;
use tracing::info;

const TEST_TIMEOUT: Duration = Duration::from_secs(600);

/// 5000 sats - 2% fee leaves comfortably more than min_melt_sats available.
const BOLT12_PAYMENT_MSAT: u64 = 5_000_000;

/// How long to wait for a failed melt quote to leave PENDING.
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(180);

async fn remaining_sats(client: &MintClient, keyset_id: &str) -> anyhow::Result<u64> {
    let keysets = client.get_keysets_lifecycle().await?;
    let keyset = keysets
        .iter()
        .find(|k| k.keyset_id == keyset_id)
        .ok_or_else(|| anyhow::anyhow!("keyset {keyset_id} not found in lifecycle"))?;
    Ok(keyset
        .melt_info
        .as_ref()
        .map(|m| m.remaining_sats)
        .unwrap_or(0))
}

/// Poll the melt quote until it leaves PENDING and return its state.
async fn wait_for_quote_resolution(mint_url: &str, quote_id: &str) -> anyhow::Result<String> {
    let url = format!("{mint_url}/v1/melt/quote/ehash/{quote_id}");
    let http = reqwest::Client::new();
    let start = tokio::time::Instant::now();
    loop {
        let body: serde_json::Value = http.get(&url).send().await?.json().await?;
        let state = body
            .get("state")
            .and_then(|s| s.as_str())
            .unwrap_or_default()
            .to_string();
        if state != "PENDING" {
            return Ok(state);
        }
        if start.elapsed() > RESOLVE_TIMEOUT {
            anyhow::bail!("melt quote {quote_id} still PENDING after {RESOLVE_TIMEOUT:?}");
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

#[tokio::test]
#[ignore]
async fn test_failed_ln_payout_returns_proofs() -> anyhow::Result<()> {
    init_tracing();

    let (wallet, hpub) = test_wallet_with_hpub();

    let mut config = DevConfig::default();
    config.ehash_mint.enabled = true;
    config.lnd.enabled = true;
    config.cln.enabled = true;
    config.mujina.forced_rate = 10;
    config.mujina.threads = 1;

    let mut env = DevEnvironment::new(config);
    env.start().await?;

    let result = timeout(TEST_TIMEOUT, run(&mut env, &wallet, &hpub)).await;
    env.stop().await.ok();
    match result {
        Ok(r) => r,
        Err(_) => anyhow::bail!("Test timed out after {}s", TEST_TIMEOUT.as_secs()),
    }
}

async fn run(env: &mut DevEnvironment, wallet: &Wallet, hpub: &str) -> anyhow::Result<()> {
    let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
    wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

    // ── Phase 1: mine → mint → rotate into melting ────────────────────────
    let mut miner = start_mujina(env.config(), hpub, "ln-failure-worker").await?;
    let quotes = wait_for_quotes(&mint_url, wallet, 1, Duration::from_secs(120)).await;
    if let Err(e) = quotes {
        miner.kill().await.ok();
        return Err(e);
    }
    let minted = mint_all_quotes(&mint_url, wallet).await;
    miner.kill().await.ok();
    let (store, total_minted) = minted?;
    info!(
        "Minted {} ehash across {} proofs",
        total_minted,
        store.proofs.len()
    );
    assert!(total_minted > 0, "must have minted some ehash");

    let offer = get_bolt12_offer(&mint_url).await?;
    let cln = ClnService::new(
        env.config().cln.clone(),
        env.config().bitcoind.clone(),
        env.config().data_dir.clone(),
    );
    cln.pay_bolt12_offer(&offer, BOLT12_PAYMENT_MSAT).await?;
    // A melt spends one keyset's proofs: melt the keyset holding the most.
    let (keyset_id, store) = largest_proof_keyset(&store)?;
    wait_for_keyset_id_state(&mint_url, &keyset_id, "melting", Duration::from_secs(60)).await?;
    let client = MintClient::new(&mint_url);
    let keyset = client
        .get_keysets_lifecycle()
        .await?
        .into_iter()
        .find(|k| k.keyset_id == keyset_id)
        .ok_or_else(|| anyhow::anyhow!("proof keyset not found in lifecycle"))?;
    assert_eq!(keyset.state, "melting", "proof keyset should be melting");
    let melt_info = keyset
        .melt_info
        .ok_or_else(|| anyhow::anyhow!("no melt_info on melting keyset"))?;
    let ratio = melt_info.ehash_to_sat_ratio;
    let remaining_before = melt_info.remaining_sats;

    // Melt every proof of the keyset.
    let (indices, _) = select_proofs_for_amount(&store, &keyset_id, store.balance())?;
    let ehash_amount: u64 = indices.iter().map(|&i| store.proofs[i].amount).sum();
    let proofs: Vec<_> = indices
        .iter()
        .map(|&i| stored_proof_to_melt(&store.proofs[i]))
        .collect();
    let sats = (ehash_amount as f64 * ratio).floor() as u64;
    info!(ehash_amount, sats, remaining_before, "Melt parameters");
    assert!(
        sats >= melt_info.min_melt_sats && sats <= remaining_before,
        "melt of {sats} sats must fit [{}, {remaining_before}]",
        melt_info.min_melt_sats
    );

    // ── Phase 2: melt with no route to the payee ──────────────────────────
    let invoice = create_lnd_invoice(env.config(), sats * 1000, "unroutable-melt").await?;
    let quote = client
        .create_melt_quote(&keyset_id, ehash_amount, &invoice)
        .await?;
    match client.execute_melt(&quote.quote, proofs.clone()).await {
        Ok(resp) => {
            info!(state = %resp.state, "Unroutable melt returned");
            assert_ne!(resp.state, "PAID", "a melt with no route must not be PAID");
        }
        Err(e) => info!("Unroutable melt rejected: {e}"),
    }
    let state = wait_for_quote_resolution(&mint_url, &quote.quote).await?;
    assert_ne!(state, "PAID", "a failed payout must never resolve to PAID");
    info!(state, "Unroutable melt quote resolved");

    assert_eq!(
        remaining_sats(&client, &keyset_id).await?,
        remaining_before,
        "a failed payout must release its liquidity reservation"
    );

    // ── Phase 3: the same proofs melt once a route exists ─────────────────
    env.setup_lnd_channel().await?;
    tokio::time::sleep(Duration::from_secs(5)).await;

    let invoice = create_lnd_invoice(env.config(), sats * 1000, "retry-melt").await?;
    let quote = client
        .create_melt_quote(&keyset_id, ehash_amount, &invoice)
        .await?;
    let resp = client.execute_melt(&quote.quote, proofs).await?;
    assert_eq!(
        resp.state, "PAID",
        "proofs from the failed melt must still be spendable"
    );
    assert_eq!(
        remaining_sats(&client, &keyset_id).await?,
        remaining_before - sats,
        "the successful melt must consume exactly its sats"
    );

    info!("Failed LN payout returned the proofs ✓");
    Ok(())
}
