//! E2E test: a wallet that dies after the mint signs keeps the ehash.
//!
//! This test:
//! 1. Starts the dev environment and mines until a quote is PAID
//! 2. Journals the quote's outputs and mints them, then drops the proofs
//!    without storing them (a crash between the mint response and the save)
//! 3. Recovers the journaled outputs via NUT-09 restore
//! 4. Verifies the store holds the full quote amount and no pending entry
//! 5. Re-minting the ISSUED quote is rejected and leaves no journal entry

use std::time::Duration;

use ehash_cli::journal::{PendingKind, PendingOutputs};
use ehash_cli::mint::premint_for_quote;
use ehash_cli::{MintRedeemer, TokenStore};
use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    init_tracing, start_mujina, test_wallet_with_hpub, wait_for_mint_api, wait_for_quotes,
};
use tokio::time::timeout;
use tracing::info;

/// Timeout for the entire test.
const TEST_TIMEOUT: Duration = Duration::from_secs(180);

/// Run with: cargo test -p ehash-tests --test e2e_mint_crash_recovery -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn test_minted_proofs_survive_a_crash_before_save() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        let (wallet, hpub) = test_wallet_with_hpub();

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.mujina.forced_rate = 10;
        config.mujina.threads = 1;

        let mut env = DevEnvironment::new(config);
        env.start().await?;
        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        let mut miner = start_mujina(env.config(), &hpub, "crash-worker").await?;

        let result = async {
            let quotes = wait_for_quotes(&mint_url, &wallet, 1, Duration::from_secs(120)).await?;
            miner.kill().await.ok();
            let quote = &quotes[0];
            info!(quote_id = %quote.quote, amount = quote.amount, "Minting with a simulated crash");

            let redeemer = MintRedeemer::new(&mint_url);
            let keyset_id = match &quote.keyset_id {
                Some(id) => id.parse()?,
                None => redeemer.get_ehash_keyset_id().await?,
            };
            let keys = redeemer.get_keyset_keys(&keyset_id).await?;

            let dir = tempfile::tempdir()?;
            let token_path = dir.path().join("tokens.json");

            // Journal, mint, then "crash": the proofs are never committed.
            let pre_mint = premint_for_quote(quote, keyset_id)?;
            let entry = PendingOutputs::new(
                PendingKind::Mint,
                Some(quote.quote.clone()),
                &mint_url,
                vec![],
                &[&pre_mint],
            );
            TokenStore::begin_pending(&token_path, &entry)?;
            let lost = redeemer
                .mint_with_premint(quote, &pre_mint, &keys, &wallet)
                .await?;
            let lost_amount: u64 = lost.iter().map(|p| u64::from(p.amount)).sum();
            assert_eq!(lost_amount, quote.amount);
            drop(lost);

            let store = TokenStore::load(&token_path)?;
            assert_eq!(store.balance(), 0, "nothing was stored before the crash");
            assert_eq!(store.pending.len(), 1);

            // Restart: recovery rebuilds the proofs from the journal.
            let recovered = redeemer.recover_pending(&token_path).await?;
            assert_eq!(recovered, quote.amount);
            let store = TokenStore::load(&token_path)?;
            assert_eq!(store.balance(), quote.amount);
            assert!(store.pending.is_empty(), "journal entry should be cleared");

            // Recovery is idempotent.
            assert_eq!(redeemer.recover_pending(&token_path).await?, 0);
            assert_eq!(TokenStore::load(&token_path)?.balance(), quote.amount);

            // The quote is ISSUED now: a second mint is rejected and does
            // not leave a journal entry behind.
            let again = redeemer
                .mint_tokens_journaled(quote, keyset_id, &keys, &wallet, &token_path)
                .await;
            assert!(again.is_err(), "re-minting an issued quote must fail");
            let store = TokenStore::load(&token_path)?;
            assert!(store.pending.is_empty());
            assert_eq!(store.balance(), quote.amount);

            info!("Recovered {} ehash after a simulated crash", recovered);
            Ok::<_, anyhow::Error>(())
        }
        .await;

        miner.kill().await.ok();
        env.stop().await.ok();
        result
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
