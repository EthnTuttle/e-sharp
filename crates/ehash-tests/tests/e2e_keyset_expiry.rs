//! E2E test: Melting keyset expires after the melting window elapses.
//!
//! This test:
//! 1. Starts the full ehash-dev environment with CLN enabled and a very short melting window
//! 2. Mines shares, waits for PAID quotes, mints tokens
//! 3. Pays the mint's BOLT12 offer to trigger keyset rotation to "melting"
//! 4. Does NOT redeem the tokens — waits for the melting window to expire
//! 5. Verifies the keyset transitions to "expired" with unredeemed tokens recorded
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_keyset_expiry -- --nocapture --ignored

use std::time::Duration;

use ehash_cli::MintClient;
use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    get_bolt12_offer, init_tracing, mint_all_quotes, pay_bolt12_offer_via_cln, start_mujina,
    test_wallet_with_hpub, wait_for_keyset_id_state, wait_for_mint_api,
    wait_for_proof_keyset_state, wait_for_quotes,
};
use tokio::time::timeout;
use tracing::{info, warn};

/// Timeout for the entire test.
const TEST_TIMEOUT: Duration = Duration::from_secs(300);

/// Very short melting window (in blocks) so the test doesn't have to mine 2016 blocks.
const MELTING_EXPIRY_BLOCKS: u64 = 5;

/// Poll interval for the mint's maintenance task (must be << TEST_TIMEOUT).
const CHECK_INTERVAL_SECS: u64 = 2;

/// How long to wait after "melting" for "expired" to appear.
/// With regtest block generation this should be fast, but allow time for propagation.
const EXPIRY_WAIT: Duration = Duration::from_secs(CHECK_INTERVAL_SECS + 30);

/// E2E test: tokens not redeemed within the melting window are forfeited (keyset → expired).
#[tokio::test]
#[ignore]
async fn test_melting_keyset_expires() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: melting keyset expiry");

        let (wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.lnd.enabled = true;
        config.cln.enabled = true;
        config.mujina.forced_rate = 10;
        config.mujina.threads = 1;
        // Shorten keyset lifecycle timers so expiry happens within the test window
        config.ehash_mint.melting_expiry_blocks = Some(MELTING_EXPIRY_BLOCKS);
        config.ehash_mint.state_check_interval_secs = Some(CHECK_INTERVAL_SECS);
        // JDC only reports chain tips in solo mode; here the mint learns the
        // height from its own node, so poll it as often as maintenance runs.
        config.ehash_mint.retarget_poll_interval_secs = Some(CHECK_INTERVAL_SECS);

        info!("Starting ehash-dev environment (with CLN, short melting window)...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        info!("Mint HTTP URL: {}", mint_url);

        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        // Phase 1: Mine shares → PAID quotes → mint tokens
        info!("Starting mujina miner...");
        let mut miner = match start_mujina(env.config(), &hpub, "expiry-worker").await {
            Ok(m) => m,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        info!("Waiting for at least 1 PAID quote...");
        let quotes =
            match wait_for_quotes(&mint_url, &wallet, 1, Duration::from_secs(120)).await {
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

        miner.kill().await.ok();

        // Phase 2: Trigger keyset rotation via BOLT12 payment
        info!("Fetching BOLT12 offer from mint...");
        let offer = match get_bolt12_offer(&mint_url).await {
            Ok(o) => {
                info!("BOLT12 offer: {}...", &o[..o.len().min(60)]);
                o
            }
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        info!("CLN paying BOLT12 offer (1 sat to trigger rotation)...");
        match pay_bolt12_offer_via_cln(env.config(), &offer).await {
            Ok(()) => info!("BOLT12 payment sent"),
            Err(e) => {
                warn!("Failed to pay BOLT12 offer: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        }

        // Every tranche keyset rotates at once; follow one holding our proofs,
        // since keysets without issuance carry nothing to forfeit.
        info!("Waiting for a proof keyset to reach 'melting' state...");
        let melting_keyset =
            match wait_for_proof_keyset_state(&mint_url, &store, "melting", Duration::from_secs(60))
                .await
            {
                Ok(k) => k,
                Err(e) => {
                    warn!("Keyset did not rotate: {}", e);
                    env.stop().await.ok();
                    return Err(e);
                }
            };
        info!(
            "Keyset {} entered 'melting' — waiting for expiry ({} blocks)...",
            melting_keyset.keyset_id, MELTING_EXPIRY_BLOCKS
        );

        // Phase 3: Advance the chain past the melting window without redeeming
        // anything. Space the blocks out so each arrives as its own chain-tip
        // update rather than being coalesced.
        let blocks = MELTING_EXPIRY_BLOCKS + 2;
        info!("Mining {} blocks to pass the melting window...", blocks);
        for _ in 0..blocks {
            if let Err(e) = env.generate_blocks(1).await {
                warn!("Failed to generate block: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
            tokio::time::sleep(Duration::from_millis(1200)).await;
        }

        let expired_keyset =
            match wait_for_keyset_id_state(
                &mint_url,
                &melting_keyset.keyset_id,
                "expired",
                EXPIRY_WAIT,
            )
            .await
            {
                Ok(k) => k,
                Err(e) => {
                    warn!("Keyset did not expire: {}", e);
                    env.stop().await.ok();
                    return Err(e);
                }
            };

        info!(
            "Keyset {} reached 'expired' state",
            expired_keyset.keyset_id
        );

        // Phase 4: Assertions
        assert_eq!(
            expired_keyset.keyset_id, melting_keyset.keyset_id,
            "The keyset that expired should be the same one that was melting"
        );
        assert_eq!(expired_keyset.state, "expired");
        assert_eq!(
            expired_keyset.redeemed_ehash, 0,
            "No ehash should have been redeemed (tokens were never melted)"
        );
        assert!(
            expired_keyset.outstanding_ehash.unwrap_or(0) > 0,
            "Keyset should still hold the signed supply of our never-melted tokens"
        );
        assert!(
            expired_keyset.melt_info.is_none(),
            "Melt info should be absent once keyset is expired"
        );

        // Verify via a fresh lifecycle query that the state persists
        let client = MintClient::new(&mint_url);
        let keysets = client.get_keysets_lifecycle().await?;
        let persisted = keysets
            .iter()
            .find(|k| k.keyset_id == expired_keyset.keyset_id)
            .ok_or_else(|| anyhow::anyhow!("Expired keyset not found in lifecycle list"))?;
        assert_eq!(persisted.state, "expired", "Expiry state should persist");

        info!(
            "Keyset expiry verified — {} ehash forfeited (never redeemed)",
            expired_keyset.outstanding_ehash.unwrap_or(0)
        );

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
