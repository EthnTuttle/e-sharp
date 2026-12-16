//! E2E test: BOLT12 payment triggers keyset rotation
//!
//! This test:
//! 1. Starts the full ehash-dev environment with CLN enabled
//! 2. Starts mujina miner, waits for PAID quotes, mints tokens
//! 3. Fetches the mint's BOLT12 offer
//! 4. CLN pays the BOLT12 offer
//! 5. Verifies the proofs' keyset rotates to "melting" state and every
//!    tranche unit has one new Active keyset

use std::time::Duration;

use ehash_cli::MintClient;
use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    get_bolt12_offer, init_tracing, mint_all_quotes, pay_bolt12_offer_via_cln, start_mujina,
    test_wallet_with_hpub, tranche_units, wait_for_mint_api, wait_for_proof_keyset_state,
    wait_for_quotes,
};
use tokio::time::timeout;
use tracing::{info, warn};

/// Timeout for the entire test (longer due to CLN channel setup ~120s).
const TEST_TIMEOUT: Duration = Duration::from_secs(360);

/// E2E test: BOLT12 payment to the mint triggers keyset rotation to "melting".
///
/// Requires the following binaries in PATH:
/// - bitcoin-node, pool_sv2, ehash-jdc, ehash-translator, ehash-mint
/// - mujina-minerd, lightningd, lightning-cli
///
/// Run with:
/// cargo test -p ehash-tests --test e2e_bolt12_rotation -- --nocapture --ignored
#[tokio::test]
#[ignore]
async fn test_bolt12_payment_triggers_keyset_rotation() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: BOLT12 payment -> keyset rotation");

        let (wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        // Enable CLN for BOLT12 testing; LND is also needed for LDK to function
        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.lnd.enabled = true;
        config.cln.enabled = true;
        config.mujina.forced_rate = 10;
        config.mujina.threads = 1;

        info!("Starting ehash-dev environment (with CLN)...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        info!("Mint HTTP URL: {}", mint_url);

        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        // Mine shares to generate PAID quotes
        info!("Starting mujina miner...");
        let mut miner = start_mujina(env.config(), &hpub, "bolt12-worker").await?;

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

        // Mint tokens from PAID quotes
        info!("Minting tokens...");
        let (store, total_minted) = match mint_all_quotes(&mint_url, &wallet).await {
            Ok(result) => result,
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

        // Fetch the BOLT12 offer from the mint
        info!("Fetching BOLT12 offer from mint...");
        let offer = match get_bolt12_offer(&mint_url).await {
            Ok(o) => {
                info!("BOLT12 offer: {}...", &o[..o.len().min(60)]);
                o
            }
            Err(e) => {
                warn!("Failed to get BOLT12 offer: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        };

        // CLN pays the BOLT12 offer
        info!("CLN paying BOLT12 offer...");
        match pay_bolt12_offer_via_cln(env.config(), &offer).await {
            Ok(()) => info!("BOLT12 payment sent"),
            Err(e) => {
                warn!("Failed to pay BOLT12 offer: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        }

        // Wait for our proofs' keyset to rotate to "melting" state
        info!("Waiting for our proofs' keyset to rotate to 'melting' state...");
        let keyset =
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

        let _melt_info = keyset
            .melt_info
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Melting keyset has no melt_info"))?;
        assert!(
            keyset.outstanding_ehash.unwrap_or(0) > 0,
            "the proofs' keyset must report the signed supply backing the payout"
        );
        // A 1-sat payment can legitimately round a tranche's slice down to
        // zero when several tranches have supply; the dust is carried forward.
        // Rotation is what this test verifies, not the dust allocation.

        // The payment rotated every tranche: each unit has exactly one Active
        // keyset, and the proofs' unit moved off the melting one.
        let lifecycle = MintClient::new(&mint_url).get_keysets_lifecycle().await?;
        for unit in tranche_units(&mint_url).await? {
            let active: Vec<_> = lifecycle
                .iter()
                .filter(|k| k.unit == unit && k.state == "active")
                .collect();
            assert_eq!(active.len(), 1, "unit {unit} should have one Active keyset");
            assert_ne!(active[0].keyset_id, keyset.keyset_id);
        }

        info!(
            "Keyset {} ({}) reached 'melting' state — BOLT12 rotation verified!",
            keyset.keyset_id, keyset.unit
        );

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
