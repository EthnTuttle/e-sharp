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
    init_tracing, mint_all_quotes, start_mujina_cpu, test_wallet_with_hpub,
    wait_for_keyset_id_state, wait_for_mint_api, wait_for_proof_keyset_state, wait_for_quotes,
};
use tokio::time::sleep;
use tokio::time::timeout;
use tracing::{info, warn};

/// Timeout for the entire test.
const TEST_TIMEOUT: Duration = Duration::from_secs(600);

/// How long to wait with bitcoind down before asserting the keyset hasn't moved.
/// Must cover at least 4 maintenance cycles (4 × 30 s) so the invariant is exercised
/// multiple times: confirmations >= maturity, RPC down, keyset must stay Calculating.
const RPC_DOWN_SOAK_SECS: u64 = 120;

/// E2E test: keyset stays in Calculating when Bitcoin RPC is unavailable.
#[tokio::test]
#[ignore]
async fn test_keyset_stays_calculating_when_rpc_fails() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: Bitcoin RPC failure + recovery");

        let (wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.solo_mode = true;
        config.mujina.threads = 4;
        // Low maturity so that even the ~4 ChainTipUpdates that arrive during
        // bitcoind's ~1 s graceful shutdown are enough to satisfy the threshold.
        config.ehash_mint.coinbase_maturity_blocks = Some(3);
        // 30 s interval gives a >25 s window between generate_blocks + stop_bitcoind
        // (~1.1 s total) and the next maintenance fire, eliminating the race where
        // maintenance sees both mature confirmations AND a live RPC.
        config.ehash_mint.state_check_interval_secs = Some(30);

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

        // Mint our quotes so we can follow the keyset credited with their
        // issuance: every tranche keyset rotates on the block, and ones with no
        // issuance get a zero payout slice.
        info!("Waiting for at least 1 PAID quote (up to 300s)...");
        if let Err(e) = wait_for_quotes(&mint_url, &wallet, 1, Duration::from_secs(300)).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }
        let (store, total_minted) = match mint_all_quotes(&mint_url, &wallet).await {
            Ok(r) => r,
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Minted {} ehash", total_minted);

        info!("Waiting for our proofs' keyset to reach 'calculating' (up to 300s)...");
        let keyset = match wait_for_proof_keyset_state(
            &mint_url,
            &store,
            "calculating",
            Duration::from_secs(300),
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
        info!("Keyset {} reached 'calculating'", keyset.keyset_id);
        miner.kill().await.ok();

        // ── Phase 2: reach coinbase maturity then stop bitcoind ────────────────
        //
        // Generate 12 blocks (> coinbase_maturity_blocks=3), then stop bitcoind
        // IMMEDIATELY without sleeping.  bitcoind's ~1 s graceful shutdown drains
        // its ZMQ buffer, so ~4–12 ChainTipUpdates reach the mint during that
        // window — well above the maturity threshold of 3.
        //
        // No sleep is intentional: any sleep risks aligning a maintenance fire with
        // the window where confirmations >= 3 AND RPC is still alive.  The 30 s
        // maintenance interval gives ~29 s of safety after the ~1.1 s stop.

        info!("Phase 2: generating 12 blocks to exceed coinbase maturity...");
        if let Err(e) = env.generate_blocks(12).await {
            env.stop().await.ok();
            return Err(e);
        }

        info!("Stopping bitcoind immediately (no propagation delay) to simulate RPC failure...");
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

        info!("Waiting for keyset {} to reach 'melting' (up to 90s)...", keyset.keyset_id);
        match wait_for_keyset_id_state(
            &mint_url,
            &keyset.keyset_id,
            "melting",
            Duration::from_secs(90),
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
