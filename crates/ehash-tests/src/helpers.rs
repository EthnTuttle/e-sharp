//! Test helper utilities.

use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use ehash_cli::{MintClient, QuoteState, Wallet};
use ehash_dev::config::DevConfig;
use tokio::process::{Child, Command};
use tokio::time::sleep;
use tracing::{debug, info};

/// Default test timeout (5 minutes).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);

/// Wait for a port to be accepting connections.
pub async fn wait_for_port(host: &str, port: u16, timeout: Duration) -> Result<()> {
    let start = std::time::Instant::now();
    let addr = format!("{}:{}", host, port);

    while start.elapsed() < timeout {
        match tokio::net::TcpStream::connect(&addr).await {
            Ok(_) => {
                debug!("Port {} is ready", port);
                return Ok(());
            }
            Err(_) => {
                sleep(Duration::from_millis(100)).await;
            }
        }
    }

    anyhow::bail!("Timeout waiting for port {} to be ready", port);
}

/// Wait for the mint HTTP API to be ready.
pub async fn wait_for_mint_api(base_url: &str, timeout: Duration) -> Result<()> {
    let start = std::time::Instant::now();
    let client = reqwest::Client::new();
    let url = format!("{}/v1/info", base_url);

    while start.elapsed() < timeout {
        match client.get(&url).send().await {
            Ok(response) if response.status().is_success() => {
                info!("Mint API at {} is ready", base_url);
                return Ok(());
            }
            _ => {
                sleep(Duration::from_millis(500)).await;
            }
        }
    }

    anyhow::bail!("Timeout waiting for mint API at {}", base_url);
}

/// Start the mujina miner process.
pub async fn start_mujina(
    config: &DevConfig,
    hpub: &str,
    worker_name: &str,
) -> Result<Child> {
    let translator_url = format!("stratum+tcp://127.0.0.1:{}", config.translator.port);
    let username = format!("{}.{}", hpub, worker_name);

    info!(
        "Starting mujina miner: {} threads, {} shares/min, user={}",
        config.mujina.threads, config.mujina.forced_rate, username
    );

    let child = Command::new(&config.mujina.bin)
        .arg("-o")
        .arg(&translator_url)
        .arg("-u")
        .arg(&username)
        .arg("-p")
        .arg("x")
        .arg("-t")
        .arg(config.mujina.threads.to_string())
        .arg("--force-rate")
        .arg(config.mujina.forced_rate.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Failed to start mujina miner")?;

    info!("Mujina miner started with PID {:?}", child.id());
    Ok(child)
}

/// Query quotes for a wallet and wait for at least `min_quotes` to appear.
pub async fn wait_for_quotes(
    mint_url: &str,
    wallet: &Wallet,
    min_quotes: usize,
    timeout: Duration,
) -> Result<Vec<ehash_cli::Quote>> {
    let start = std::time::Instant::now();
    let client = MintClient::new(mint_url);

    while start.elapsed() < timeout {
        match client
            .query_quotes_by_pubkey(wallet, None, QuoteState::Paid)
            .await
        {
            Ok(quotes) => {
                debug!("Found {} quotes", quotes.len());
                if quotes.len() >= min_quotes {
                    info!("Found {} quotes (>= {} required)", quotes.len(), min_quotes);
                    return Ok(quotes);
                }
            }
            Err(e) => {
                debug!("Quote query failed: {}", e);
            }
        }

        sleep(Duration::from_secs(2)).await;
    }

    anyhow::bail!(
        "Timeout waiting for {} quotes (got fewer)",
        min_quotes
    );
}

/// Generate a test wallet with a known seed (for reproducible tests).
pub fn test_wallet() -> Wallet {
    // Use a deterministic secret key for testing
    // This is the sha256("ehash-test-wallet")
    let secret_hex = "7a1e4e1c2f5d7c9b3a8f6e2d1c0b9a8f7e6d5c4b3a2f1e0d9c8b7a6f5e4d3c2b";
    Wallet::from_hex(secret_hex).expect("valid test secret key")
}

/// Generate a test wallet and return it along with its hpub.
pub fn test_wallet_with_hpub() -> (Wallet, String) {
    let wallet = test_wallet();
    let hpub = wallet.public_key_hpub();
    (wallet, hpub)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_test_wallet_is_deterministic() {
        let wallet1 = test_wallet();
        let wallet2 = test_wallet();
        assert_eq!(wallet1.public_key_hex(), wallet2.public_key_hex());
    }

    #[test]
    fn test_test_wallet_hpub() {
        let (_, hpub) = test_wallet_with_hpub();
        assert!(hpub.starts_with("hpub1"));
    }
}
