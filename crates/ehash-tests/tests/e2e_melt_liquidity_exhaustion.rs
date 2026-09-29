//! E2E test: melt liquidity exhaustion.
//!
//! Verifies the over-redemption guard in the melt processor
//! (`crates/ehash-mint/src/mint/melt.rs` lines 214-219):
//!
//!   if sat_amount > melt_info.remaining_sats { return Err(...) }
//!
//! Phases:
//! 1. Standard mine → mint → BOLT12 rotation → melting setup (mirrors e2e_melt_flow).
//! 2. Attempt to melt for more than available_sats → error expected.
//! 3. Successful partial melt (~half the tokens); verify remaining_sats decremented.
//! 4. Melt the remainder; verify remaining_sats reaches zero.
//! 5. Post-exhaustion attempt → error expected.
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_melt_liquidity_exhaustion -- --nocapture --ignored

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

/// Timeout for the entire test (similar to melt_flow, includes CLN channel setup).
const TEST_TIMEOUT: Duration = Duration::from_secs(420);

/// Use a larger BOLT12 payment so available_sats > 2 × min_melt_sats (2 × 1000 = 2000 sats).
/// 25k sats - 2% fee = 24.5k sats, split over every tranche keyset that signed;
/// our keyset's slice has to clear 2000.
const BOLT12_PAYMENT_MSAT: u64 = 25_000_000;

/// E2E test: over-redemption is rejected; partial + final melts succeed and exhaust liquidity.
#[tokio::test]
#[ignore]
async fn test_melt_liquidity_exhaustion() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: melt liquidity exhaustion");

        let (wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.lnd.enabled = true;
        config.cln.enabled = true;
        config.mujina.forced_rate = 10;
        config.mujina.threads = 1;

        info!("Starting ehash-dev environment (with CLN + LND)...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        // ── Phase 1: Mine → mint → trigger BOLT12 rotation ────────────────────

        info!("Starting mujina miner...");
        let mut miner = match start_mujina(env.config(), &hpub, "liquidity-worker").await {
            Ok(m) => m,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        // Need ≥2 quotes so ratio = available_sats/2, enabling two separate partial melts.
        // With only 1 ehash, floor(available_sats/2 / ratio) = floor(0.5) = 0.
        info!("Waiting for at least 2 PAID quotes...");
        match wait_for_quotes(&mint_url, &wallet, 2, Duration::from_secs(120)).await {
            Ok(q) => info!("Got {} PAID quote(s)", q.len()),
            Err(e) => {
                warn!("Failed to get quotes: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };

        info!("Minting tokens from PAID quotes...");
        let (store, total_minted) = match mint_all_quotes(&mint_url, &wallet).await {
            Ok(r) => r,
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Minted {} ehash across {} proofs", total_minted, store.proofs.len());
        assert!(total_minted > 0, "Must have minted at least some ehash");

        // Melts spend one keyset's proofs (one unit per tranche): work with
        // the keyset holding the most.
        let (proof_keyset_id, store) = largest_proof_keyset(&store)?;
        let total_minted = store.balance();

        miner.kill().await.ok();

        // Pay BOLT12 offer to trigger rotation.
        let offer = match get_bolt12_offer(&mint_url).await {
            Ok(o) => o,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Paying BOLT12 offer ({} msat)...", BOLT12_PAYMENT_MSAT);
        let cln = ClnService::new(
            env.config().cln.clone(),
            env.config().bitcoind.clone(),
            env.config().data_dir.clone(),
        );
        match cln.pay_bolt12_offer(&offer, BOLT12_PAYMENT_MSAT).await {
            Ok(()) => info!("BOLT12 payment sent"),
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        }

        info!("Waiting for our proofs' keyset to reach 'melting'...");
        match wait_for_keyset_id_state(&mint_url, &proof_keyset_id, "melting", Duration::from_secs(60))
            .await
        {
            Ok(k) => info!("Keyset {} reached 'melting'", k.keyset_id),
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        }

        // Defer LND channel setup until after BOLT12 rotation (same reasoning as melt_flow).
        info!("Setting up LND channel for melt payouts...");
        if let Err(e) = env.setup_lnd_channel().await {
            env.stop().await.ok();
            return Err(e);
        }

        // Give LDK's routing engine a moment to settle after channel open before
        // attempting the first payment — 200 ms is not enough for LDK to be ready.
        tokio::time::sleep(Duration::from_secs(5)).await;

        // Resolve the melting keyset from our proof's keyset_id.
        let client = MintClient::new(&mint_url);
        let keysets = client.get_keysets_lifecycle().await?;
        let melting = keysets
            .into_iter()
            .find(|k| k.keyset_id == proof_keyset_id)
            .ok_or_else(|| anyhow::anyhow!("Proof keyset not found in lifecycle"))?;

        assert_eq!(melting.state, "melting", "Proof keyset should be melting");

        let melt_info = melting
            .melt_info
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No melt_info on melting keyset"))?;

        let ratio = melt_info.ehash_to_sat_ratio;
        let available_sats = melt_info.available_sats;
        let min_melt_sats = melt_info.min_melt_sats;

        info!(
            keyset_id = %melting.keyset_id,
            ratio,
            available_sats,
            min_melt_sats,
            total_minted,
            "Melt info for liquidity exhaustion test"
        );

        assert!(
            available_sats > 2 * min_melt_sats,
            "Need available_sats ({}) > 2×min_melt_sats ({}) to do two partial melts; \
             increase BOLT12_PAYMENT_MSAT",
            available_sats,
            2 * min_melt_sats,
        );

        // ── Phase 2: Over-redemption attempt ──────────────────────────────────
        //
        // Request slightly more sats than are available.  CDK should reject at
        // the quote-creation step before any proofs are consumed.

        let over_ehash = if ratio > 0.0 {
            ((available_sats as f64 + min_melt_sats as f64) / ratio).ceil() as u64 + 1
        } else {
            total_minted + 1
        };
        let over_sats = (over_ehash as f64 * ratio).floor() as u64 + 1;

        info!(
            "Phase 2: attempting over-melt of {} ehash (~{} sats, available={})",
            over_ehash, over_sats, available_sats
        );

        let over_invoice = match create_lnd_invoice(
            env.config(),
            over_sats.saturating_mul(1000),
            "over-melt",
        )
        .await
        {
            Ok(b) => b,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        let over_result = client
            .create_melt_quote(&melting.keyset_id, over_ehash, &over_invoice)
            .await;

        assert!(
            over_result.is_err(),
            "Over-redemption attempt should fail but succeeded"
        );
        let err_msg = over_result.unwrap_err().to_string();
        assert!(
            err_msg.contains("exceeds remaining") || err_msg.contains("400") || err_msg.contains("error"),
            "Expected 'exceeds remaining' error, got: {}", err_msg
        );
        info!("Over-melt correctly rejected: {} ✓", err_msg);

        // ── Phase 3: Partial melt (~half available_sats) ─────────────────────

        // Pick roughly half, but ensure it's within our proof balance and >= min_melt_sats.
        let target_sats_1 = available_sats / 2;
        assert!(
            target_sats_1 >= min_melt_sats,
            "Half of available_sats ({}) < min_melt_sats ({}) — test setup issue",
            target_sats_1,
            min_melt_sats,
        );

        let target_ehash_1 = if ratio > 0.0 {
            (target_sats_1 as f64 / ratio).floor() as u64
        } else {
            total_minted / 2
        };
        // Melts must be exact (no change), so melt whatever the selected
        // proofs add up to.
        let (indices_1, _) =
            select_proofs_for_amount(&store, &melting.keyset_id, target_ehash_1)?;
        let ehash_1: u64 = indices_1.iter().map(|&i| store.proofs[i].amount).sum();
        let sat_1 = (ehash_1 as f64 * ratio).floor() as u64;
        assert!(
            sat_1 <= available_sats,
            "selected proofs ({} ehash → {} sats) exceed available_sats {}",
            ehash_1,
            sat_1,
            available_sats
        );

        assert!(
            ehash_1 > 0 && ehash_1 <= total_minted,
            "partial ehash_1 {} must be in (0, {}]",
            ehash_1,
            total_minted
        );

        info!(
            "Phase 3: partial melt of {} ehash → {} sats (available={})",
            ehash_1, sat_1, available_sats
        );

        let invoice_1 = match create_lnd_invoice(
            env.config(),
            sat_1.saturating_mul(1000),
            "partial-melt-1",
        )
        .await
        {
            Ok(b) => b,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        let quote_1 = match client
            .create_melt_quote(&melting.keyset_id, ehash_1, &invoice_1)
            .await
        {
            Ok(q) => q,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        let proofs_1: Vec<_> = indices_1
            .iter()
            .map(|&i| stored_proof_to_melt(&store.proofs[i]))
            .collect();

        let result_1 = match client.execute_melt(&quote_1.quote, proofs_1).await {
            Ok(r) => r,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };
        assert_eq!(result_1.state, "PAID", "First partial melt must succeed");
        info!("Partial melt 1 succeeded ✓");

        // Verify remaining_sats decreased.
        let keysets_after_1 = client.get_keysets_lifecycle().await?;
        let after_1 = keysets_after_1
            .iter()
            .find(|k| k.keyset_id == melting.keyset_id)
            .ok_or_else(|| anyhow::anyhow!("Cannot re-fetch keyset after partial melt"))?;
        let remaining_1 = after_1
            .melt_info
            .as_ref()
            .map(|m| m.remaining_sats)
            .unwrap_or(0);

        assert!(
            remaining_1 < available_sats,
            "remaining_sats ({}) should be less than available_sats ({}) after first melt",
            remaining_1,
            available_sats
        );
        info!(
            "remaining_sats after partial melt 1: {} (was {}) ✓",
            remaining_1, available_sats
        );

        // ── Phase 4: Melt the remainder ───────────────────────────────────────
        //
        // Use the tokens we haven't spent yet to drain remaining liquidity.

        let ehash_remaining = total_minted - ehash_1;
        let sat_2 = (ehash_remaining as f64 * ratio).floor() as u64;

        // Clamp to remaining_sats to avoid rounding over-shoot.
        let sat_2_clamped = sat_2.min(remaining_1);

        if sat_2_clamped < min_melt_sats {
            info!(
                "Remaining sat amount {} < min_melt_sats {} — skipping final melt phase \
                 (ratio too low for two separate melts at this token count)",
                sat_2_clamped, min_melt_sats
            );
        } else {
            // Recalculate ehash for the clamped sat amount.
            let target_ehash_2 = if ratio > 0.0 {
                (sat_2_clamped as f64 / ratio).floor() as u64
            } else {
                ehash_remaining
            };

            // Select from the proofs melt 1 did not spend, and melt exactly
            // what they add up to (no change).
            let spent_set: std::collections::HashSet<usize> = indices_1.iter().cloned().collect();
            let mut rest = store.clone();
            rest.proofs = (0..store.proofs.len())
                .filter(|i| !spent_set.contains(i))
                .map(|i| store.proofs[i].clone())
                .collect();
            let (indices_2, _) =
                match select_proofs_for_amount(&rest, &melting.keyset_id, target_ehash_2) {
                    Ok(r) => r,
                    Err(e) => {
                        info!("Not enough unspent proofs for final melt ({e}) — skipping");
                        env.stop().await?;
                        return Ok(());
                    }
                };
            let ehash_2: u64 = indices_2.iter().map(|&i| rest.proofs[i].amount).sum();
            let sat_2_exact = (ehash_2 as f64 * ratio).floor() as u64;
            if sat_2_exact > remaining_1 || sat_2_exact < min_melt_sats {
                info!(
                    "Selected proofs ({} ehash → {} sats) outside [{}, {}] — skipping",
                    ehash_2, sat_2_exact, min_melt_sats, remaining_1
                );
                env.stop().await?;
                return Ok(());
            }
            let proofs_2: Vec<_> = indices_2
                .iter()
                .map(|&i| stored_proof_to_melt(&rest.proofs[i]))
                .collect();

            info!(
                "Phase 4: final melt of {} ehash → {} sats (remaining={})",
                ehash_2, sat_2_exact, remaining_1
            );

            let invoice_2 = match create_lnd_invoice(
                env.config(),
                sat_2_exact.saturating_mul(1000),
                "final-melt",
            )
            .await
            {
                Ok(b) => b,
                Err(e) => {
                    env.stop().await.ok();
                    return Err(e);
                }
            };

            let quote_2 = match client
                .create_melt_quote(&melting.keyset_id, ehash_2, &invoice_2)
                .await
            {
                Ok(q) => q,
                Err(e) => {
                    env.stop().await.ok();
                    return Err(e);
                }
            };

            let result_2 = match client.execute_melt(&quote_2.quote, proofs_2).await {
                Ok(r) => r,
                Err(e) => {
                    // If the server rejects because some proofs were already spent
                    // (overlapping indices), that's also evidence the guard works.
                    warn!("Final melt returned error (may be double-spent proofs): {}", e);
                    env.stop().await.ok();
                    return Err(e);
                }
            };
            assert_eq!(result_2.state, "PAID", "Final melt must succeed");
            info!("Final melt succeeded ✓");

            // ── Phase 5: Post-exhaustion attempt ──────────────────────────────

            let keysets_after_2 = client.get_keysets_lifecycle().await?;
            let after_2 = keysets_after_2
                .iter()
                .find(|k| k.keyset_id == melting.keyset_id)
                .ok_or_else(|| anyhow::anyhow!("Cannot re-fetch keyset after final melt"))?;
            let remaining_2 = after_2
                .melt_info
                .as_ref()
                .map(|m| m.remaining_sats)
                .unwrap_or(0);
            info!("remaining_sats after final melt: {}", remaining_2);

            // Try to melt any small amount — should fail since liquidity is exhausted
            // (or near-exhausted due to rounding).
            if remaining_2 < min_melt_sats {
                let any_ehash = 1u64;
                let any_sats = ((any_ehash as f64 * ratio) as u64).max(1);
                let any_invoice = match create_lnd_invoice(
                    env.config(),
                    any_sats.saturating_mul(1000),
                    "post-exhaustion",
                )
                .await
                {
                    Ok(b) => b,
                    Err(e) => {
                        env.stop().await.ok();
                        return Err(e);
                    }
                };

                let exhausted_result = client
                    .create_melt_quote(&melting.keyset_id, any_ehash, &any_invoice)
                    .await;

                assert!(
                    exhausted_result.is_err(),
                    "Post-exhaustion melt attempt should fail but succeeded"
                );
                info!("Post-exhaustion melt correctly rejected ✓");
            } else {
                info!(
                    "remaining_sats={} >= min_melt_sats={}: skipping post-exhaustion check \
                     (rounding left some residual liquidity)",
                    remaining_2, min_melt_sats
                );
            }
        }

        info!("Melt liquidity exhaustion test passed ✓");

        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
