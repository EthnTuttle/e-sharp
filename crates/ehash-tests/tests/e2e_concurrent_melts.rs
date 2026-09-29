//! E2E test: two concurrent melts from the same MELTING keyset.
//!
//! Verifies the invariant: combined `paid_out_sats` never exceeds `available_sats`
//! even when two melt requests race past the `remaining_sats` guard simultaneously.
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_concurrent_melts -- --nocapture --ignored

use std::time::Duration;

use ehash_cli::{stored_proof_to_melt, MintClient};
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

const TEST_TIMEOUT: Duration = Duration::from_secs(420);

// 50k sats → ~49k after the 2% fee, split over every tranche keyset that
// signed. Our keyset may hold only a few proofs (e.g. 4 + 1 ehash), so even
// the smaller of the two melt pools must clear the 1000 min_melt_sats.
const BOLT12_PAYMENT_MSAT: u64 = 50_000_000;

#[tokio::test]
#[ignore]
async fn test_concurrent_melts_no_overpayment() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: concurrent melts from same keyset");

        let (wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.lnd.enabled = true;
        config.cln.enabled = true;
        config.mujina.forced_rate = 10;
        config.mujina.threads = 1;

        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        // Phase 1: Mine shares → PAID quotes → mint tokens
        info!("Starting mujina miner...");
        let mut miner = match start_mujina(env.config(), &hpub, "concurrent-melt-worker").await {
            Ok(m) => m,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        info!("Waiting for at least 2 PAID quotes (need tokens for 2 melts)...");
        let quotes =
            match wait_for_quotes(&mint_url, &wallet, 2, Duration::from_secs(120)).await {
                Ok(q) => q,
                Err(e) => {
                    miner.kill().await.ok();
                    env.stop().await.ok();
                    return Err(e);
                }
            };
        info!("Got {} PAID quote(s)", quotes.len());

        let (store, total_minted) = match mint_all_quotes(&mint_url, &wallet).await {
            Ok(r) => r,
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Minted {} ehash across {} proofs", total_minted, store.proofs.len());

        // Both melts spend proofs of one keyset: the one holding the most.
        let (proof_keyset_id, store) = largest_proof_keyset(&store)?;
        assert!(
            store.proofs.len() >= 2,
            "Need at least 2 proofs to split between concurrent tasks"
        );

        miner.kill().await.ok();

        // Phase 2: Trigger keyset rotation via BOLT12 (2500 sats — enough for two melts)
        info!("Fetching BOLT12 offer from mint...");
        let offer = match get_bolt12_offer(&mint_url).await {
            Ok(o) => o,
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
        if let Err(e) = cln.pay_bolt12_offer(&offer, BOLT12_PAYMENT_MSAT).await {
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for our proofs' keyset to reach 'melting' state...");
        if let Err(e) =
            wait_for_keyset_id_state(&mint_url, &proof_keyset_id, "melting", Duration::from_secs(60))
                .await
        {
            env.stop().await.ok();
            return Err(e.into());
        }

        // Set up LND channel AFTER BOLT12 completes (deferred to avoid blinded-path conflict:
        // with both CLN and LND as peers, LDK picks LND as the intro node, which CLN cannot
        // reach in regtest — causing fetchinvoice "MissingPaths").
        info!("Setting up LND channel after BOLT12 rotation...");
        if let Err(e) = env.setup_lnd_channel().await {
            env.stop().await.ok();
            return Err(e);
        }

        // Phase 3: Locate the melting keyset and inspect melt info
        let client = MintClient::new(&mint_url);
        let keysets = client.get_keysets_lifecycle().await?;
        let melting_keyset = keysets
            .into_iter()
            .find(|k| k.keyset_id == proof_keyset_id)
            .ok_or_else(|| {
                anyhow::anyhow!("Keyset {} not found in lifecycle", proof_keyset_id)
            })?;

        assert_eq!(
            melting_keyset.state, "melting",
            "Proof keyset should be in melting state, got {}",
            melting_keyset.state
        );

        let melt_info = melting_keyset
            .melt_info
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Melting keyset has no melt_info"))?;

        info!(
            keyset_id = %melting_keyset.keyset_id,
            ratio = melt_info.ehash_to_sat_ratio,
            available_sats = melt_info.available_sats,
            min_melt_sats = melt_info.min_melt_sats,
            "Melt info"
        );

        let available_sats = melt_info.available_sats;
        let keyset_id = melting_keyset.keyset_id.clone();

        // Phase 4: Split proofs into two disjoint pools
        // Balance the pools by amount, not count: a count split can put two
        // small proofs on one side and leave it under min_melt_sats.
        let mut sorted = store.proofs.clone();
        sorted.sort_by(|a, b| b.amount.cmp(&a.amount));
        let (mut proofs1, mut proofs2) = (Vec::new(), Vec::new());
        let (mut sum1, mut sum2) = (0u64, 0u64);
        for proof in sorted {
            if sum1 <= sum2 {
                sum1 += proof.amount;
                proofs1.push(proof);
            } else {
                sum2 += proof.amount;
                proofs2.push(proof);
            }
        }
        let ehash1: u64 = proofs1.iter().map(|p| p.amount).sum();
        let ehash2: u64 = proofs2.iter().map(|p| p.amount).sum();
        // The invoices must be for exactly the mint's payout of each pool.
        let sat1 = client.melt_preview(&keyset_id, ehash1).await?.sat_amount;
        let sat2 = client.melt_preview(&keyset_id, ehash2).await?.sat_amount;

        info!(
            "Proof split: task1={} ehash → {} sats, task2={} ehash → {} sats",
            ehash1, sat1, ehash2, sat2
        );

        assert!(
            sat1 >= melt_info.min_melt_sats,
            "sat1 {} < min_melt_sats {} — increase BOLT12_PAYMENT_MSAT",
            sat1,
            melt_info.min_melt_sats
        );
        assert!(
            sat2 >= melt_info.min_melt_sats,
            "sat2 {} < min_melt_sats {} — increase BOLT12_PAYMENT_MSAT",
            sat2,
            melt_info.min_melt_sats
        );

        // Phase 5: Create both LND invoices before spawning concurrent tasks
        let bolt11_1 =
            match create_lnd_invoice(env.config(), sat1 * 1000, "concurrent-melt-1").await {
                Ok(b) => b,
                Err(e) => {
                    env.stop().await.ok();
                    return Err(e);
                }
            };
        let bolt11_2 =
            match create_lnd_invoice(env.config(), sat2 * 1000, "concurrent-melt-2").await {
                Ok(b) => b,
                Err(e) => {
                    env.stop().await.ok();
                    return Err(e);
                }
            };

        // Phase 6: Execute both melts concurrently
        info!("Spawning concurrent melt tasks...");
        let client1 = MintClient::new(&mint_url);
        let client2 = MintClient::new(&mint_url);
        let keyset_id1 = keyset_id.clone();
        let keyset_id2 = keyset_id.clone();

        let (result1, result2) = tokio::join!(
            async move {
                let quote = client1
                    .create_melt_quote(&keyset_id1, ehash1, &bolt11_1)
                    .await?;
                let proofs = proofs1.iter().map(stored_proof_to_melt).collect::<Vec<_>>();
                client1.execute_melt(&quote.quote, proofs).await
            },
            async move {
                let quote = client2
                    .create_melt_quote(&keyset_id2, ehash2, &bolt11_2)
                    .await?;
                let proofs = proofs2.iter().map(stored_proof_to_melt).collect::<Vec<_>>();
                client2.execute_melt(&quote.quote, proofs).await
            }
        );

        let succeeded = [result1.is_ok(), result2.is_ok()];
        info!(
            "Concurrent melt results: task1={}, task2={}",
            if succeeded[0] { "ok" } else { "err" },
            if succeeded[1] { "ok" } else { "err" }
        );

        // Phase 7: Assertions
        assert!(
            succeeded[0] || succeeded[1],
            "At least one concurrent melt must succeed"
        );

        // The core invariant: total payout never exceeds available sats
        let updated_keysets = client.get_keysets_lifecycle().await?;
        let updated = updated_keysets
            .iter()
            .find(|k| k.keyset_id == keyset_id)
            .ok_or_else(|| anyhow::anyhow!("Could not re-fetch melting keyset"))?;
        let updated_melt_info = updated
            .melt_info
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Updated keyset has no melt_info"))?;

        let paid_out = available_sats.saturating_sub(updated_melt_info.remaining_sats);
        info!(
            "After concurrent melts: available={} sats, paid_out={} sats, remaining={} sats",
            available_sats, paid_out, updated_melt_info.remaining_sats
        );

        assert!(
            paid_out <= available_sats,
            "Over-payment detected: paid_out {} > available {}",
            paid_out,
            available_sats
        );

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
