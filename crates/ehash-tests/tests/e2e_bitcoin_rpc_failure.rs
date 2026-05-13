//! E2E test: Bitcoin RPC failure + recovery.
//!
//! Verifies the critical invariant documented in keyset/manager.rs:
//! "If Bitcoin RPC is configured but fails, do NOT fall back to mock."
//!
//! A keyset that has reached coinbase maturity MUST stay in Calculating if
//! the RPC call to query the coinbase value fails.  Only when the RPC is
//! restored should the keyset transition to Melting.
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_bitcoin_rpc_failure -- --nocapture --ignored

use std::time::Duration;

use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    init_tracing, start_mujina_cpu, test_wallet_with_hpub, wait_for_keyset_id_state,
    wait_for_keyset_state, wait_for_mint_api,
};
use tokio::time::sleep;
use tokio::time::timeout;
use tracing::{info, warn};

/// Timeout for the entire test.
const TEST_TIMEOUT: Duration = Duration::from_secs(300);

/// How long to wait with bitcoind down before asserting the keyset hasn't moved.
const RPC_DOWN_SOAK_SECS: u64 = 20;

/// E2E test: keyset stays in Calculating when Bitcoin RPC is unavailable.
#[tokio::test]
#[ignore]
async fn test_keyset_stays_calculating_when_rpc_fails() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: Bitcoin RPC failure + recovery");

        let (_wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.solo_mode = true;
        config.mujina.threads = 4;
        // Use short maturity so we reach the confirmation threshold quickly.
        config.ehash_mint.coinbase_maturity_blocks = Some(5);
        // Fast background check so we hit the RPC failure path promptly.
        config.ehash_mint.state_check_interval_secs = Some(2);

        info!("Starting ehash-dev environment (solo mode)...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        // ── Phase 1: mine a block → keyset enters Calculating ─────────────────

        info!("Phase 1: starting mujina CPU miner...");
        let mut miner = match start_mujina_cpu(env.config(), &hpub, "rpc-fail-worker").await {
            Ok(m) => m,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        // Kickstart block so the miner receives a mining.notify.
        sleep(Duration::from_secs(3)).await;
        info!("Generating kickstart block...");
        if let Err(e) = env.generate_blocks(1).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for keyset to reach 'calculating' (up to 300s)...");
        let keyset = match wait_for_keyset_state(&mint_url, "calculating", Duration::from_secs(300)).await {
            Ok(k) => k,
            Err(e) => {
                warn!("Keyset did not reach calculating: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Keyset {} reached 'calculating'", keyset.keyset_id);
        miner.kill().await.ok();

        // ── Phase 2: reach coinbase maturity then stop bitcoind ────────────────
        //
        // Generate 6 blocks (> coinbase_maturity_blocks=5).  The mint's background
        // check (every 2 s) will see confirmations >= 5 and attempt to query the
        // coinbase value via Bitcoin RPC.  We stop bitcoind before that can succeed.

        info!("Phase 2: generating 6 blocks to reach coinbase maturity...");
        if let Err(e) = env.generate_blocks(6).await {
            env.stop().await.ok();
            return Err(e);
        }

        info!("Stopping bitcoind to simulate RPC failure...");
        if let Err(e) = env.stop_bitcoind().await {
            warn!("Failed to stop bitcoind: {}", e);
            env.stop().await.ok();
            return Err(e);
        }

        // ── Phase 3: assert keyset stays in Calculating while RPC is down ─────
        //
        // Wait long enough for several background check cycles to fire.
        // Each cycle tries the RPC, gets a connection error, logs the error, and
        // skips the transition.  The keyset must remain in Calculating.

        info!(
            "Waiting {}s with RPC down — keyset must NOT transition...",
            RPC_DOWN_SOAK_SECS
        );
        sleep(Duration::from_secs(RPC_DOWN_SOAK_SECS)).await;

        let client = ehash_cli::MintClient::new(&mint_url);
        let keysets = client
            .get_keysets_lifecycle()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to query lifecycle: {}", e))?;

        let still_calculating = keysets
            .iter()
            .any(|k| k.keyset_id == keyset.keyset_id && k.state == "calculating");

        assert!(
            still_calculating,
            "Keyset {} must remain in 'calculating' while RPC is down, but its state is: {:?}",
            keyset.keyset_id,
            keysets.iter().find(|k| k.keyset_id == keyset.keyset_id).map(|k| &k.state),
        );
        info!("Confirmed: keyset stayed in 'calculating' while RPC was down ✓");

        // ── Phase 4: restart bitcoind → keyset transitions to Melting ─────────

        info!("Phase 4: restarting bitcoind...");
        if let Err(e) = env.restart_bitcoind().await {
            env.stop().await.ok();
            return Err(e);
        }
        info!("Bitcoind restarted");

        // Generate a block to produce a ChainTipUpdate that triggers the background check.
        if let Err(e) = env.generate_blocks(1).await {
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for keyset {} to reach 'melting' (up to 60s)...", keyset.keyset_id);
        match wait_for_keyset_id_state(
            &mint_url,
            &keyset.keyset_id,
            "melting",
            Duration::from_secs(60),
        )
        .await
        {
            Ok(k) => {
                let melt_info = k
                    .melt_info
                    .as_ref()
                    .expect("Melting keyset should have melt_info");
                assert!(
                    melt_info.available_sats > 0,
                    "available_sats should be > 0 after successful RPC recovery"
                );
                info!(
                    "Keyset {} reached 'melting' with {} sats after RPC recovery ✓",
                    k.keyset_id, melt_info.available_sats
                );
            }
            Err(e) => {
                warn!("Keyset did not reach melting after RPC recovery: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        }

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
