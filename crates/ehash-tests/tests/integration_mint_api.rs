//! Integration test for the mint HTTP API.
//!
//! This test runs the ehash-mint binary and tests the NUT-28 quote lookup API,
//! the tranche units in `/v1/tranches`, and the per-unit NUT-04/NUT-05
//! settings in `/v1/info`.
//! It's a lighter-weight test that doesn't require the full mining stack.

use std::time::Duration;

use ehash_cli::{MintClient, QuoteState};
use ehash_tests::helpers::{init_tracing, test_wallet_with_hpub, wait_for_mint_api};
use portalloc::port_alloc;

use tokio::process::{Child, Command};
use tokio::time::timeout;
use tracing::info;

/// Test timeout.
const TEST_TIMEOUT: Duration = Duration::from_secs(60);

/// Start ehash-mint from the built binary.
async fn start_mint(data_dir: &std::path::Path, http_port: u16, sv2_port: u16) -> anyhow::Result<Child> {
    // Create config file
    let config_path = data_dir.join("mint.toml");
    let config_content = format!(
        r#"
[sv2]
listen_host = "127.0.0.1"
listen_port = {}
# Using test keys (not for production!)
authority_public_key = "9a003c5a9183db1b057cdf5c48c31546c7e9a07a6e0494dce6d974dd45821a3c"
authority_secret_key = "4b1e3f2b62df15d5acd3c8e3e3e5f0d4c7b6a59483726150f9d2e1c0b9a8f7e6"

[mint]
listen_host = "127.0.0.1"
listen_port = {}
name = "Test Mint"
description = "Test mint for integration testing"
base_reward = 1000
block_bonus_multiplier = 100
quote_expiry_secs = 86400

[database]
type = "sqlite"
path = "{}"
"#,
        sv2_port,
        http_port,
        data_dir.join("mint.db").display()
    );
    tokio::fs::write(&config_path, &config_content).await?;

    // Find the ehash-mint binary
    let mint_bin = std::env::var("EHASH_MINT_BIN")
        .unwrap_or_else(|_| "ehash-mint".to_string());

    info!("Starting ehash-mint from: {}", mint_bin);
    info!("Config: {}", config_path.display());

    // Nothing reads the mint's output, so send it to a file rather than a
    // pipe that would fill and stall the mint.
    let log = std::fs::File::create(data_dir.join("mint.log"))?;
    let child = Command::new(&mint_bin)
        .arg("--config")
        .arg(&config_path)
        .stdout(log.try_clone()?)
        .stderr(log)
        .kill_on_drop(true)
        .spawn()?;

    Ok(child)
}

/// Test that the mint HTTP API starts and responds to requests.
///
/// Run with: cargo test -p ehash-tests --test integration_mint_api -- --nocapture --ignored
#[tokio::test]
#[ignore] // Requires ehash-mint binary
async fn test_mint_api_starts() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        // Create temp directory
        let temp_dir = tempfile::tempdir()?;
        let data_dir = temp_dir.path();

        // Allocate dynamic ports to avoid conflicts in parallel test runs
        let http_port = port_alloc(1).expect("failed to allocate HTTP port");
        let sv2_port = port_alloc(1).expect("failed to allocate Sv2 port");
        let mut mint = start_mint(data_dir, http_port, sv2_port).await?;

        // Wait for API to be ready
        let mint_url = format!("http://127.0.0.1:{}", http_port);
        info!("Waiting for mint API at {}...", mint_url);

        match wait_for_mint_api(&mint_url, Duration::from_secs(30)).await {
            Ok(()) => info!("Mint API is ready!"),
            Err(e) => {
                mint.kill().await.ok();
                return Err(e);
            }
        }

        // Test wallet
        let (wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        // Query quotes (should be empty initially)
        let client = MintClient::new(&mint_url);
        let quotes = client
            .query_quotes_by_pubkey(&wallet, None, QuoteState::All)
            .await?;

        info!("Found {} quotes (expected 0 initially)", quotes.len());
        assert_eq!(quotes.len(), 0, "Should have no quotes initially");

        if let Err(e) = check_units(&client, &mint_url).await {
            mint.kill().await.ok();
            return Err(e);
        }

        // Cleanup
        mint.kill().await.ok();
        info!("Test passed!");

        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

/// Tranche `i` is unit `ehash-t{i}`; `/v1/info` offers the ehash method for
/// minting in the tranche units only, and for melting in those plus the
/// legacy `ehash` unit (drain only).
async fn check_units(client: &MintClient, mint_url: &str) -> anyhow::Result<()> {
    let tranches = client.get_tranches().await?.tranches;
    anyhow::ensure!(!tranches.is_empty(), "mint lists no tranches");
    let units: Vec<String> = tranches.iter().map(|t| t.unit.clone()).collect();
    for t in &tranches {
        anyhow::ensure!(
            t.unit == format!("ehash-t{}", t.index),
            "tranche {} has unit {:?}",
            t.index,
            t.unit
        );
    }

    let info: serde_json::Value = reqwest::get(format!("{mint_url}/v1/info"))
        .await?
        .json()
        .await?;
    let ehash_units = |nut: &str| -> Vec<String> {
        info["nuts"][nut]["methods"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|m| m["method"] == "ehash")
            .filter_map(|m| m["unit"].as_str().map(str::to_string))
            .collect()
    };
    let mint_units = ehash_units("4");
    let melt_units = ehash_units("5");
    info!(?units, ?mint_units, ?melt_units, "ehash units");

    anyhow::ensure!(
        mint_units == units,
        "NUT-04 ehash units {mint_units:?} should be the tranche units {units:?}"
    );
    let mut expected = units.clone();
    expected.push("ehash".to_string());
    anyhow::ensure!(
        melt_units == expected,
        "NUT-05 ehash units {melt_units:?} should be {expected:?}"
    );
    Ok(())
}
