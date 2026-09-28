//! E2E test: Mine shares -> Query quotes -> Mint tokens -> Verify balance
//!
//! This test:
//! 1. Starts the full ehash-dev environment (bitcoind, pool, JDS, JDC, translator, ehash-mint)
//! 2. Starts mujina miner with a test hpub
//! 3. Waits for shares to be mined and quotes to be created
//! 4. Queries quotes via NUT-28 API and verifies them
//! 5. Mints tokens from all paid quotes
//! 6. Verifies the wallet balance matches the minted amount

use std::time::Duration;

use ehash_cli::{MintClient, QuoteState};
use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    assert_jdc_no_unexpected_fallback, init_tracing, mint_all_quotes, start_mujina,
    test_wallet_with_hpub, tranche_units, wait_for_jdc_jd_active, wait_for_mint_api,
    wait_for_quotes,
};

use tokio::time::timeout;
use tracing::{info, warn};

/// Timeout for the entire test.
const TEST_TIMEOUT: Duration = Duration::from_secs(180); // 3 minutes

/// E2E test: Mine shares, query quotes, verify
///
/// This test requires the following binaries to be available in PATH:
/// - bitcoin-node (Bitcoin Core with IPC support)
/// - pool_sv2
/// - ehash-jdc
/// - ehash-translator
/// - ehash-mint
/// - mujina-minerd
///
/// Run with: cargo test -p ehash-tests --test e2e_quote_flow -- --nocapture
#[tokio::test]
#[ignore] // Requires full environment - run explicitly with --ignored
async fn test_mine_shares_and_query_quotes() -> anyhow::Result<()> {
    init_tracing();

    // Wrap entire test in timeout
    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: mine shares -> query quotes -> verify");

        // Create test wallet with deterministic keys
        let (wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);
        info!("Test wallet pubkey: {}", wallet.public_key_hex());

        // Configure environment
        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        
        // Use a lower forced rate for faster testing
        config.mujina.forced_rate = 10; // 10 shares/min
        config.mujina.threads = 1;

        // Start the environment
        info!("Starting ehash-dev environment...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        // Get the allocated ports from the environment's config (after start)
        let mint_http_port = env.config().ehash_mint.http_port;
        let mint_url = format!("http://127.0.0.1:{}", mint_http_port);
        info!("Mint HTTP URL: {}", mint_url);

        // Wait for mint API to be ready
        info!("Waiting for mint API to be ready...");
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        // Start mujina miner
        info!("Starting mujina miner...");
        let mut miner = start_mujina(env.config(), &hpub, "test-worker").await?;

        // Wait for at least 2 quotes to be created
        info!("Waiting for quotes to be created...");
        let quotes = match wait_for_quotes(&mint_url, &wallet, 2, Duration::from_secs(120)).await {
            Ok(q) => q,
            Err(e) => {
                warn!("Failed to get quotes: {}", e);
                // Still try to clean up
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };

        // Pool mode must really be pool mode: the embedded JDS accepted a
        // custom job (otherwise the JDC silently mines solo).
        let logs_dir = env.manager().logs_dir().clone();
        if let Err(e) = wait_for_jdc_jd_active(&logs_dir, Duration::from_secs(30)).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        // Verify quotes: each is in the unit of the tranche its shares fell in
        let units = tranche_units(&mint_url).await?;
        info!("Verifying {} quotes (tranche units {:?})...", quotes.len(), units);
        for quote in &quotes {
            info!(
                "Quote: id={}, amount={}, state={}, unit={}",
                quote.quote, quote.amount, quote.state, quote.unit
            );

            // Verify quote properties
            assert!(!quote.quote.is_empty(), "Quote ID should not be empty");
            assert!(quote.amount > 0, "Quote amount should be > 0");
            assert_eq!(quote.state, "PAID", "Quote state should be PAID");
            assert!(
                quote.unit.starts_with("ehash-t") && units.contains(&quote.unit),
                "Quote unit {} should be one of the tranche units {:?}",
                quote.unit,
                units
            );
        }

        // Query quotes with different filters
        info!("Testing quote queries with filters...");
        let client = MintClient::new(&mint_url);

        // Query all states
        let all_quotes = client
            .query_quotes_by_pubkey(&wallet, None, QuoteState::All)
            .await?;
        info!("All quotes: {}", all_quotes.len());
        assert!(all_quotes.len() >= 2, "Should have at least 2 quotes");

        // Query with a unit filter: the per-unit results partition all quotes
        let mut per_unit = 0;
        for unit in &units {
            let unit_quotes = client
                .query_quotes_by_pubkey(&wallet, Some(unit.as_str()), QuoteState::All)
                .await?;
            info!("{} quotes: {}", unit, unit_quotes.len());
            assert!(unit_quotes.iter().all(|q| &q.unit == unit));
            per_unit += unit_quotes.len();
        }
        assert_eq!(
            all_quotes.len(),
            per_unit,
            "Every quote should be in a tranche unit"
        );

        // Mint tokens from all paid quotes
        info!("Minting tokens from {} paid quotes...", quotes.len());
        let (_store, minted_balance) = mint_all_quotes(&mint_url, &wallet).await?;
        info!("Minted {} ehash total", minted_balance);
        assert!(minted_balance > 0, "Minted balance should be > 0");

        // Verify the minted amount matches the sum of quote amounts
        let expected: u64 = quotes.iter().map(|q| q.amount).sum();
        assert_eq!(
            minted_balance, expected,
            "Minted balance should match sum of quote amounts"
        );
        info!("Balance verified: {} ehash", minted_balance);

        if let Err(e) = assert_jdc_no_unexpected_fallback(&logs_dir).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        // Clean up
        info!("Test passed! Cleaning up...");
        miner.kill().await.ok();
        env.stop().await?;

        info!("E2E test completed successfully!");
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

/// Quick smoke test that just verifies the test wallet is correct.
#[test]
fn test_wallet_determinism() {
    let (wallet1, hpub1) = test_wallet_with_hpub();
    let (wallet2, hpub2) = test_wallet_with_hpub();

    assert_eq!(hpub1, hpub2, "Test wallet should be deterministic");
    assert_eq!(
        wallet1.public_key_hex(),
        wallet2.public_key_hex(),
        "Public keys should match"
    );

    println!("Test wallet hpub: {}", hpub1);
    println!("Test wallet pubkey: {}", wallet1.public_key_hex());
}
