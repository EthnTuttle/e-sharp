//! E2E test: mine shares → mint tokens → melt tokens via Lightning invoice
//!
//! This test:
//! 1. Starts the full ehash-dev environment with CLN enabled
//! 2. Mines shares, waits for PAID quotes, mints tokens
//! 3. Pays the mint's BOLT12 offer (100 sats) to trigger keyset rotation to "melting"
//! 4. Creates a CLN bolt11 invoice for the expected sat payout
//! 5. Executes melt with the token proofs
//! 6. Verifies the mint recorded the redemption correctly
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_melt_flow -- --nocapture --ignored

use std::time::Duration;

use ehash_cli::{select_proofs_for_amount, stored_proof_to_melt, MintClient};
use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_dev::services::cln::ClnService;
use ehash_tests::helpers::{
    create_lnd_invoice, get_bolt12_offer, init_tracing, largest_proof_keyset, mint_all_quotes,
    start_mujina, test_wallet_with_hpub, wait_for_keyset_id_state, wait_for_mint_api,
    wait_for_quotes,
};
use tokio::time::timeout;
use tracing::{info, warn};

/// Timeout for the entire test (longer due to CLN channel setup ~120s).
const TEST_TIMEOUT: Duration = Duration::from_secs(420);

/// Pay 12k sats via BOLT12. The pool is split over every tranche keyset
/// that signed, so our keyset's slice is a fraction of it; this keeps that
/// slice above min_melt_sats (1000).
const BOLT12_PAYMENT_MSAT: u64 = 12_000_000;

/// E2E test: mine shares → mint tokens → melt tokens for sats via Lightning.
#[tokio::test]
#[ignore]
async fn test_mine_shares_mint_melt() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: mine -> mint -> melt");

        let (wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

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

        // Phase 1: Mine shares → PAID quotes → mint tokens
        info!("Starting mujina miner...");
        let mut miner = match start_mujina(env.config(), &hpub, "melt-worker").await {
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

        // A melt spends one keyset's proofs; melt the keyset holding the most.
        let (proof_keyset_id, store) = largest_proof_keyset(&store)?;
        let keyset_ehash = store.balance();

        miner.kill().await.ok();

        // Phase 2: Trigger keyset rotation via BOLT12 payment (100 sats)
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

        info!("CLN paying BOLT12 offer ({} msat)...", BOLT12_PAYMENT_MSAT);
        let cln = ClnService::new(
            env.config().cln.clone(),
            env.config().bitcoind.clone(),
            env.config().data_dir.clone(),
        );
        match cln.pay_bolt12_offer(&offer, BOLT12_PAYMENT_MSAT).await {
            Ok(()) => info!("BOLT12 payment sent"),
            Err(e) => {
                warn!("Failed to pay BOLT12 offer: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        }

        info!("Waiting for our proofs' keyset to reach 'melting' state...");
        match wait_for_keyset_id_state(&mint_url, &proof_keyset_id, "melting", Duration::from_secs(60))
            .await
        {
            Ok(k) => info!("Keyset {} reached 'melting'", k.keyset_id),
            Err(e) => {
                warn!("Keyset did not rotate: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        }

        // Phase 2b: Set up LND→LDK channel now that BOLT12 payment is complete.
        // start() defers LND channel setup when CLN is enabled to avoid a blinded path
        // conflict: with two channels (LND and CLN as peers), LDK picks LND as the blinded
        // path intro node, which CLN cannot reach in regtest → fetchinvoice "MissingPaths".
        info!("Setting up LND channel after BOLT12 rotation...");
        match env.setup_lnd_channel().await {
            Ok(()) => info!("LND channel ready for melt payouts"),
            Err(e) => {
                warn!("Failed to set up LND channel: {}", e);
                env.stop().await.ok();
                return Err(e);
            }
        }

        // Phase 3: Find our melting keyset by matching proof keyset_id
        let client = MintClient::new(&mint_url);
        let keysets = client.get_keysets_lifecycle().await?;
        let melting_keyset = keysets
            .into_iter()
            .find(|k| k.keyset_id == proof_keyset_id)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "Keyset {} (from proofs) not found in lifecycle",
                    proof_keyset_id
                )
            })?;

        assert_eq!(
            melting_keyset.state, "melting",
            "Proof keyset {} should be in melting state, got {}",
            proof_keyset_id, melting_keyset.state
        );

        let melt_info = melting_keyset
            .melt_info
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Melting keyset has no melt_info"))?;

        info!(
            keyset_id = %melting_keyset.keyset_id,
            ratio = melt_info.ehash_to_sat_ratio,
            available_sats = melt_info.available_sats,
            remaining_sats = melt_info.remaining_sats,
            min_melt_sats = melt_info.min_melt_sats,
            "Melt info"
        );

        // Phase 4: Ask the mint for the payout of our proofs (the invoice
        // must be for exactly that amount) and create an invoice for it
        let ehash_amount = keyset_ehash;
        let preview = client
            .melt_preview(&melting_keyset.keyset_id, ehash_amount)
            .await?;
        assert!(preview.allowed, "melt not allowed: {:?}", preview.reason);
        let sat_amount = preview.sat_amount;

        assert!(
            sat_amount >= melt_info.min_melt_sats,
            "sat_amount {} < min_melt_sats {} — increase BOLT12_PAYMENT_MSAT",
            sat_amount,
            melt_info.min_melt_sats
        );
        assert!(
            sat_amount <= melt_info.remaining_sats,
            "sat_amount {} > remaining_sats {}",
            sat_amount,
            melt_info.remaining_sats
        );

        // Use LND invoice — LDK has a direct bidirectional channel with LND (opened via
        // setup_lightning_channel with 500k sats pushed), so LDK can route to LND without
        // needing gossip. CLN invoices fail because LDK can't find a route to CLN (alias
        // SCID mismatch for private channels in regtest).
        let invoice_msats = sat_amount * 1000;
        info!(
            "Creating LND bolt11 invoice for {} msats ({} sats)...",
            invoice_msats, sat_amount
        );
        let bolt11 =
            match create_lnd_invoice(env.config(), invoice_msats, "ehash-melt-test").await {
                Ok(b) => {
                    info!("LND invoice: {}...", &b[..b.len().min(40)]);
                    b
                }
                Err(e) => {
                    env.stop().await.ok();
                    return Err(e);
                }
            };

        // Phase 5: Create melt quote and execute melt
        info!(
            "Creating melt quote: {} ehash -> {} sats...",
            ehash_amount, sat_amount
        );
        let quote = match client
            .create_melt_quote(&melting_keyset.keyset_id, ehash_amount, &bolt11)
            .await
        {
            Ok(q) => {
                info!("Melt quote: {} (state={})", q.quote, q.state);
                q
            }
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        let (proof_indices, _overage) =
            select_proofs_for_amount(&store, &melting_keyset.keyset_id, ehash_amount)?;
        let proofs_for_melt: Vec<_> = proof_indices
            .iter()
            .map(|&i| stored_proof_to_melt(&store.proofs[i]))
            .collect();
        info!("Executing melt with {} proofs...", proofs_for_melt.len());

        let melt_result = match client.execute_melt(&quote.quote, proofs_for_melt).await {
            Ok(r) => r,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!(
            "Melt result: state={}, amount={}",
            melt_result.state, melt_result.amount
        );

        // Phase 6: Assertions
        assert_eq!(melt_result.state, "PAID", "Melt should complete with Paid state");
        assert_eq!(
            melt_result.amount, ehash_amount,
            "Melted amount should match requested ehash_amount"
        );

        // Verify keyset redemption counters updated
        let updated_keysets = client.get_keysets_lifecycle().await?;
        let updated = updated_keysets
            .iter()
            .find(|k| k.keyset_id == melting_keyset.keyset_id)
            .ok_or_else(|| anyhow::anyhow!("Could not re-fetch melting keyset"))?;

        assert_eq!(
            updated.redeemed_ehash, ehash_amount,
            "redeemed_ehash should equal the melted amount"
        );

        let updated_melt_info = updated
            .melt_info
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Updated keyset has no melt_info"))?;

        assert!(
            updated_melt_info.remaining_sats < melt_info.remaining_sats,
            "remaining_sats should decrease after melt: {} -> {}",
            melt_info.remaining_sats,
            updated_melt_info.remaining_sats
        );

        info!(
            "Melt flow verified — redeemed {} ehash for {} sats",
            ehash_amount, sat_amount
        );

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
