//! E2E test: Mine shares -> Query quotes -> Mint tokens -> Verify balance
//!
//! This test:
//! 1. Starts the full ehash-dev environment (bitcoind, pool, JDS, JDC, translator, ehash-mint)
//! 2. Starts mujina miner with a test hpub
//! 3. Waits for shares to be mined and quotes to be created
//! 4. Mints tokens from all PAID quotes
//! 5. Verifies the resulting token balance

use std::time::Duration;

use ehash_cli::TokenStore;
use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{
    assert_jdc_no_unexpected_fallback, init_tracing, mint_all_quotes, start_mujina,
    test_wallet_with_hpub, wait_for_jdc_jd_active, wait_for_mint_api, wait_for_quotes,
};
use tokio::time::timeout;
use tracing::{info, warn};

/// Timeout for the entire test.
const TEST_TIMEOUT: Duration = Duration::from_secs(180);

/// E2E test: Mine shares, mint tokens, verify balance.
///
/// Requires the following binaries in PATH or fork build dirs:
/// - bitcoin-node, pool_sv2, ehash-jdc, ehash-translator, ehash-mint, mujina-minerd
///
/// Run with: cargo test -p ehash-tests --test e2e_quote_to_token -- --ignored --nocapture
#[tokio::test]
#[ignore]
async fn test_mine_shares_mint_tokens_verify_balance() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: mine shares -> mint tokens -> verify balance");

        let (wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.mujina.forced_rate = 10; // 10 shares/min for faster quoting
        config.mujina.threads = 1;

        info!("Starting ehash-dev environment...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        info!("Mint HTTP URL: {}", mint_url);

        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        info!("Starting mujina miner...");
        let mut miner = start_mujina(env.config(), &hpub, "test-worker").await?;

        info!("Waiting for at least 2 PAID quotes...");
        let quotes = match wait_for_quotes(&mint_url, &wallet, 2, Duration::from_secs(120)).await {
            Ok(q) => q,
            Err(e) => {
                warn!("Failed to get quotes: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Got {} PAID quotes", quotes.len());

        // Pool mode must really be pool mode: the embedded JDS accepted a
        // custom job (otherwise the JDC silently mines solo).
        let logs_dir = env.manager().logs_dir().clone();
        if let Err(e) = wait_for_jdc_jd_active(&logs_dir, Duration::from_secs(30)).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        info!("Minting tokens from all PAID quotes...");
        let (store, total_minted) = match mint_all_quotes(&mint_url, &wallet).await {
            Ok(result) => result,
            Err(e) => {
                warn!("Failed to mint quotes: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };

        // Verify minting results
        info!("Verifying minted tokens (total={})...", total_minted);

        assert!(total_minted > 0, "Should have minted at least some ehash");
        assert!(!store.proofs.is_empty(), "Token store should contain proofs");
        assert_eq!(
            store.balance(),
            total_minted,
            "TokenStore balance should equal total minted"
        );

        // All proofs should reference our mint
        for proof in &store.proofs {
            assert_eq!(
                proof.mint_url, mint_url,
                "All proofs should reference the test mint"
            );
            assert!(proof.amount > 0, "Each proof should have a positive amount");
            assert!(!proof.secret.is_empty(), "Each proof should have a secret");
            assert!(!proof.c.is_empty(), "Each proof should have a C value");
        }

        // Every quote we saw should have been minted
        assert!(
            store.proofs.len() >= quotes.len(),
            "Should have at least as many proofs as quotes (quotes={}, proofs={})",
            quotes.len(),
            store.proofs.len()
        );

        info!(
            "Test passed! Minted {} ehash across {} proofs from {} quotes",
            total_minted,
            store.proofs.len(),
            quotes.len()
        );

        if let Err(e) = assert_jdc_no_unexpected_fallback(&logs_dir).await {
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        miner.kill().await.ok();
        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}

/// Unit test: TokenStore::balance() returns the sum of all proof amounts.
#[test]
fn test_token_store_balance_is_sum() {
    use ehash_cli::StoredProof;

    let mut store = TokenStore::default();
    assert_eq!(store.balance(), 0, "Empty store has zero balance");

    store.add_proofs(vec![
        StoredProof {
            amount: 64,
            keyset_id: "test_keyset".to_string(),
            secret: "secret1".to_string(),
            c: "c1".to_string(),
            mint_url: "http://localhost:8092".to_string(),
        },
        StoredProof {
            amount: 32,
            keyset_id: "test_keyset".to_string(),
            secret: "secret2".to_string(),
            c: "c2".to_string(),
            mint_url: "http://localhost:8092".to_string(),
        },
        StoredProof {
            amount: 4,
            keyset_id: "test_keyset".to_string(),
            secret: "secret3".to_string(),
            c: "c3".to_string(),
            mint_url: "http://localhost:8092".to_string(),
        },
    ]);

    assert_eq!(store.balance(), 100, "Balance should be sum of all amounts");
    assert_eq!(store.proofs.len(), 3, "Store should contain 3 proofs");
}
