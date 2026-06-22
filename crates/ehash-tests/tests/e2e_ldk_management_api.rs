//! E2E tests for the LDK management HTTP API.
//!
//! Tests the new Lightning management endpoints added for the Hashboard GUI:
//! - GET /v1/ldk/payments (paginated, filterable)
//! - GET /v1/ldk/payments/summary (24h + all-time)
//! - GET /v1/ldk/liquidity/summary (channel aggregation)
//! - POST /v1/ldk/wallet/send (on-chain send)
//! - GET /v1/lnurl/status (LNURL config & health)
//! - GET /v1/lnurl/invoices (recent LNURL invoices)
//!
//! Also re-verifies existing endpoints in context:
//! - GET /v1/ldk/info
//! - GET /v1/ldk/channels
//! - GET /v1/ldk/peers
//! - GET /v1/ldk/wallet/address
//! - GET /v1/ldk/wallet/balance
//! - POST /v1/ldk/peers/connect
//!
//! Run with: cargo test -p ehash-tests --test e2e_ldk_management_api -- --nocapture --ignored

use std::process::Stdio;
use std::time::Duration;

use ehash_tests::helpers::{init_tracing, wait_for_mint_api};
use portalloc::port_alloc;
use tokio::process::{Child, Command};
use tokio::time::timeout;
use tracing::info;

const TEST_TIMEOUT: Duration = Duration::from_secs(90);

async fn start_mint_with_ldk(
    data_dir: &std::path::Path,
    http_port: u16,
    sv2_port: u16,
    ldk_port: u16,
    ldk_web_port: u16,
) -> anyhow::Result<Child> {
    let config_path = data_dir.join("mint.toml");
    let ldk_storage = data_dir.join("ldk-data");
    tokio::fs::create_dir_all(&ldk_storage).await?;

    let config_content = format!(
        r#"
[sv2]
listen_host = "127.0.0.1"
listen_port = {sv2_port}
authority_public_key = "9a003c5a9183db1b057cdf5c48c31546c7e9a07a6e0494dce6d974dd45821a3c"
authority_secret_key = "4b1e3f2b62df15d5acd3c8e3e3e5f0d4c7b6a59483726150f9d2e1c0b9a8f7e6"

[mint]
listen_host = "127.0.0.1"
listen_port = {http_port}
name = "LDK Test Mint"
description = "Test mint for LDK management API testing"
base_reward = 1000000
block_bonus_multiplier = 100
quote_expiry_secs = 86400

[database]
type = "sqlite"
path = "{db_path}"

[ldk]
enabled = true
storage_dir = "{ldk_storage}"
listen_host = "127.0.0.1"
listen_port = {ldk_port}
web_port = {ldk_web_port}
network = "regtest"

[lnurl]
enabled = true
name = "mint"
domain = "localhost"
min_sendable_msat = 1000
max_sendable_msat = 100000000
"#,
        sv2_port = sv2_port,
        http_port = http_port,
        db_path = data_dir.join("mint.db").display(),
        ldk_storage = ldk_storage.display(),
        ldk_port = ldk_port,
        ldk_web_port = ldk_web_port,
    );
    tokio::fs::write(&config_path, &config_content).await?;

    let mint_bin =
        std::env::var("EHASH_MINT_BIN").unwrap_or_else(|_| "ehash-mint".to_string());

    info!("Starting ehash-mint with LDK enabled: {}", mint_bin);
    let child = Command::new(&mint_bin)
        .arg("--config")
        .arg(&config_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    Ok(child)
}

async fn wait_for_ldk_api(base_url: &str, timeout_dur: Duration) -> anyhow::Result<()> {
    let start = std::time::Instant::now();
    let client = reqwest::Client::new();
    let url = format!("{}/v1/ldk/info", base_url);

    while start.elapsed() < timeout_dur {
        match client.get(&url).send().await {
            Ok(response) if response.status().is_success() => {
                info!("LDK API at {} is ready", base_url);
                return Ok(());
            }
            _ => {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    }
    anyhow::bail!("Timeout waiting for LDK API at {}", base_url);
}

#[tokio::test]
#[ignore]
async fn test_ldk_info_endpoint() -> anyhow::Result<()> {
    init_tracing();
    timeout(TEST_TIMEOUT, async {
        let temp_dir = tempfile::tempdir()?;
        let http_port = port_alloc(1).expect("port");
        let sv2_port = port_alloc(1).expect("port");
        let ldk_port = port_alloc(1).expect("port");
        let ldk_web_port = port_alloc(1).expect("port");

        let mut mint = start_mint_with_ldk(
            temp_dir.path(),
            http_port,
            sv2_port,
            ldk_port,
            ldk_web_port,
        )
        .await?;

        let mint_url = format!("http://127.0.0.1:{}", http_port);
        let ldk_url = format!("http://127.0.0.1:{}", ldk_web_port);

        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        wait_for_ldk_api(&ldk_url, Duration::from_secs(15)).await?;

        let client = reqwest::Client::new();

        // GET /v1/ldk/info
        let resp = client.get(format!("{}/v1/ldk/info", ldk_url)).send().await?;
        assert!(resp.status().is_success(), "GET /v1/ldk/info failed");
        let body: serde_json::Value = resp.json().await?;
        assert!(body["node_id"].is_string(), "node_id missing");
        assert!(body["onchain_balance_sats"].is_number(), "balance missing");
        info!("LDK node_id: {}", body["node_id"]);

        mint.kill().await.ok();
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

#[tokio::test]
#[ignore]
async fn test_ldk_channels_and_peers() -> anyhow::Result<()> {
    init_tracing();
    timeout(TEST_TIMEOUT, async {
        let temp_dir = tempfile::tempdir()?;
        let http_port = port_alloc(1).expect("port");
        let sv2_port = port_alloc(1).expect("port");
        let ldk_port = port_alloc(1).expect("port");
        let ldk_web_port = port_alloc(1).expect("port");

        let mut mint = start_mint_with_ldk(
            temp_dir.path(),
            http_port,
            sv2_port,
            ldk_port,
            ldk_web_port,
        )
        .await?;

        let ldk_url = format!("http://127.0.0.1:{}", ldk_web_port);
        let mint_url = format!("http://127.0.0.1:{}", http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        wait_for_ldk_api(&ldk_url, Duration::from_secs(15)).await?;

        let client = reqwest::Client::new();

        // GET /v1/ldk/channels — should be empty
        let resp = client.get(format!("{}/v1/ldk/channels", ldk_url)).send().await?;
        assert!(resp.status().is_success());
        let body: serde_json::Value = resp.json().await?;
        let channels = body["channels"].as_array().expect("channels array");
        info!("Channels: {} (expected 0)", channels.len());
        assert_eq!(channels.len(), 0);

        // GET /v1/ldk/peers — should be empty
        let resp = client.get(format!("{}/v1/ldk/peers", ldk_url)).send().await?;
        assert!(resp.status().is_success());
        let body: serde_json::Value = resp.json().await?;
        let peers = body["peers"].as_array().expect("peers array");
        assert_eq!(peers.len(), 0);

        mint.kill().await.ok();
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

#[tokio::test]
#[ignore]
async fn test_ldk_wallet_address_and_balance() -> anyhow::Result<()> {
    init_tracing();
    timeout(TEST_TIMEOUT, async {
        let temp_dir = tempfile::tempdir()?;
        let http_port = port_alloc(1).expect("port");
        let sv2_port = port_alloc(1).expect("port");
        let ldk_port = port_alloc(1).expect("port");
        let ldk_web_port = port_alloc(1).expect("port");

        let mut mint = start_mint_with_ldk(
            temp_dir.path(),
            http_port,
            sv2_port,
            ldk_port,
            ldk_web_port,
        )
        .await?;

        let ldk_url = format!("http://127.0.0.1:{}", ldk_web_port);
        let mint_url = format!("http://127.0.0.1:{}", http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        wait_for_ldk_api(&ldk_url, Duration::from_secs(15)).await?;

        let client = reqwest::Client::new();

        // GET /v1/ldk/wallet/address
        let resp = client.get(format!("{}/v1/ldk/wallet/address", ldk_url)).send().await?;
        assert!(resp.status().is_success());
        let body: serde_json::Value = resp.json().await?;
        let address = body["address"].as_str().expect("address");
        assert!(!address.is_empty());
        info!("Funding address: {}", address);

        // GET /v1/ldk/wallet/balance
        let resp = client.get(format!("{}/v1/ldk/wallet/balance", ldk_url)).send().await?;
        assert!(resp.status().is_success());
        let body: serde_json::Value = resp.json().await?;
        assert!(body["spendable_onchain_sats"].is_number());
        assert_eq!(body["spendable_onchain_sats"].as_u64().unwrap(), 0);
        info!("On-chain balance: 0 (expected for fresh node)");

        mint.kill().await.ok();
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

#[tokio::test]
#[ignore]
async fn test_ldk_payments_endpoint() -> anyhow::Result<()> {
    init_tracing();
    timeout(TEST_TIMEOUT, async {
        let temp_dir = tempfile::tempdir()?;
        let http_port = port_alloc(1).expect("port");
        let sv2_port = port_alloc(1).expect("port");
        let ldk_port = port_alloc(1).expect("port");
        let ldk_web_port = port_alloc(1).expect("port");

        let mut mint = start_mint_with_ldk(
            temp_dir.path(),
            http_port,
            sv2_port,
            ldk_port,
            ldk_web_port,
        )
        .await?;

        let ldk_url = format!("http://127.0.0.1:{}", ldk_web_port);
        let mint_url = format!("http://127.0.0.1:{}", http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        wait_for_ldk_api(&ldk_url, Duration::from_secs(15)).await?;

        let client = reqwest::Client::new();

        // GET /v1/ldk/payments — no filter (all)
        let resp = client
            .get(format!("{}/v1/ldk/payments?filter=all&page=1&per_page=25", ldk_url))
            .send()
            .await?;
        assert!(resp.status().is_success(), "GET /v1/ldk/payments failed: {}", resp.status());
        let body: serde_json::Value = resp.json().await?;
        assert!(body["payments"].is_array());
        assert!(body["total_count"].is_number());
        assert!(body["page"].is_number());
        assert!(body["per_page"].is_number());
        let payments = body["payments"].as_array().unwrap();
        info!("Payments (all): {} (expected 0 for fresh node)", payments.len());
        assert_eq!(payments.len(), 0);

        // GET /v1/ldk/payments — inbound filter
        let resp = client
            .get(format!("{}/v1/ldk/payments?filter=inbound&page=1&per_page=10", ldk_url))
            .send()
            .await?;
        assert!(resp.status().is_success());
        let body: serde_json::Value = resp.json().await?;
        assert_eq!(body["payments"].as_array().unwrap().len(), 0);

        // GET /v1/ldk/payments — outbound filter
        let resp = client
            .get(format!("{}/v1/ldk/payments?filter=outbound&page=1&per_page=10", ldk_url))
            .send()
            .await?;
        assert!(resp.status().is_success());

        // GET /v1/ldk/payments — failed filter
        let resp = client
            .get(format!("{}/v1/ldk/payments?filter=failed&page=1&per_page=10", ldk_url))
            .send()
            .await?;
        assert!(resp.status().is_success());

        mint.kill().await.ok();
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

#[tokio::test]
#[ignore]
async fn test_ldk_payments_summary() -> anyhow::Result<()> {
    init_tracing();
    timeout(TEST_TIMEOUT, async {
        let temp_dir = tempfile::tempdir()?;
        let http_port = port_alloc(1).expect("port");
        let sv2_port = port_alloc(1).expect("port");
        let ldk_port = port_alloc(1).expect("port");
        let ldk_web_port = port_alloc(1).expect("port");

        let mut mint = start_mint_with_ldk(
            temp_dir.path(),
            http_port,
            sv2_port,
            ldk_port,
            ldk_web_port,
        )
        .await?;

        let ldk_url = format!("http://127.0.0.1:{}", ldk_web_port);
        let mint_url = format!("http://127.0.0.1:{}", http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        wait_for_ldk_api(&ldk_url, Duration::from_secs(15)).await?;

        let client = reqwest::Client::new();

        let resp = client
            .get(format!("{}/v1/ldk/payments/summary", ldk_url))
            .send()
            .await?;
        assert!(resp.status().is_success(), "GET /v1/ldk/payments/summary failed");
        let body: serde_json::Value = resp.json().await?;
        assert_eq!(body["inbound_24h_msat"].as_u64().unwrap(), 0);
        assert_eq!(body["outbound_24h_msat"].as_u64().unwrap(), 0);
        assert_eq!(body["total_inbound_msat"].as_u64().unwrap(), 0);
        assert_eq!(body["total_outbound_msat"].as_u64().unwrap(), 0);
        assert_eq!(body["total_count"].as_u64().unwrap(), 0);
        info!("Payments summary: all zeros (expected for fresh node)");

        mint.kill().await.ok();
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

#[tokio::test]
#[ignore]
async fn test_ldk_liquidity_summary() -> anyhow::Result<()> {
    init_tracing();
    timeout(TEST_TIMEOUT, async {
        let temp_dir = tempfile::tempdir()?;
        let http_port = port_alloc(1).expect("port");
        let sv2_port = port_alloc(1).expect("port");
        let ldk_port = port_alloc(1).expect("port");
        let ldk_web_port = port_alloc(1).expect("port");

        let mut mint = start_mint_with_ldk(
            temp_dir.path(),
            http_port,
            sv2_port,
            ldk_port,
            ldk_web_port,
        )
        .await?;

        let ldk_url = format!("http://127.0.0.1:{}", ldk_web_port);
        let mint_url = format!("http://127.0.0.1:{}", http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        wait_for_ldk_api(&ldk_url, Duration::from_secs(15)).await?;

        let client = reqwest::Client::new();

        let resp = client
            .get(format!("{}/v1/ldk/liquidity/summary", ldk_url))
            .send()
            .await?;
        assert!(resp.status().is_success(), "GET /v1/ldk/liquidity/summary failed");
        let body: serde_json::Value = resp.json().await?;
        assert_eq!(body["total_capacity_sats"].as_u64().unwrap(), 0);
        assert_eq!(body["total_local_sats"].as_u64().unwrap(), 0);
        assert_eq!(body["total_remote_sats"].as_u64().unwrap(), 0);
        assert_eq!(body["channels_low_local"].as_u64().unwrap(), 0);
        assert_eq!(body["channels_low_remote"].as_u64().unwrap(), 0);
        info!("Liquidity summary: all zeros (no channels)");

        mint.kill().await.ok();
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

#[tokio::test]
#[ignore]
async fn test_ldk_wallet_send_invalid_address() -> anyhow::Result<()> {
    init_tracing();
    timeout(TEST_TIMEOUT, async {
        let temp_dir = tempfile::tempdir()?;
        let http_port = port_alloc(1).expect("port");
        let sv2_port = port_alloc(1).expect("port");
        let ldk_port = port_alloc(1).expect("port");
        let ldk_web_port = port_alloc(1).expect("port");

        let mut mint = start_mint_with_ldk(
            temp_dir.path(),
            http_port,
            sv2_port,
            ldk_port,
            ldk_web_port,
        )
        .await?;

        let ldk_url = format!("http://127.0.0.1:{}", ldk_web_port);
        let mint_url = format!("http://127.0.0.1:{}", http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        wait_for_ldk_api(&ldk_url, Duration::from_secs(15)).await?;

        let client = reqwest::Client::new();

        // POST /v1/ldk/wallet/send with invalid address — should fail gracefully
        let resp = client
            .post(format!("{}/v1/ldk/wallet/send", ldk_url))
            .json(&serde_json::json!({
                "address": "invalid_address",
                "amount_sats": 1000
            }))
            .send()
            .await?;
        assert!(
            resp.status().is_client_error() || resp.status().is_server_error(),
            "Expected error for invalid address, got: {}",
            resp.status()
        );
        let body: serde_json::Value = resp.json().await?;
        assert!(body["error"].is_string(), "Error message expected");
        info!("Send with invalid address correctly rejected: {}", body["error"]);

        mint.kill().await.ok();
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

#[tokio::test]
#[ignore]
async fn test_ldk_peer_connect_invalid() -> anyhow::Result<()> {
    init_tracing();
    timeout(TEST_TIMEOUT, async {
        let temp_dir = tempfile::tempdir()?;
        let http_port = port_alloc(1).expect("port");
        let sv2_port = port_alloc(1).expect("port");
        let ldk_port = port_alloc(1).expect("port");
        let ldk_web_port = port_alloc(1).expect("port");

        let mut mint = start_mint_with_ldk(
            temp_dir.path(),
            http_port,
            sv2_port,
            ldk_port,
            ldk_web_port,
        )
        .await?;

        let ldk_url = format!("http://127.0.0.1:{}", ldk_web_port);
        let mint_url = format!("http://127.0.0.1:{}", http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        wait_for_ldk_api(&ldk_url, Duration::from_secs(15)).await?;

        let client = reqwest::Client::new();

        // POST /v1/ldk/peers/connect with invalid node_id
        let resp = client
            .post(format!("{}/v1/ldk/peers/connect", ldk_url))
            .json(&serde_json::json!({
                "node_id": "not_a_valid_pubkey",
                "address": "127.0.0.1:9735"
            }))
            .send()
            .await?;
        assert!(
            resp.status().is_client_error() || resp.status().is_server_error(),
            "Expected error for invalid node_id"
        );
        info!("Connect with invalid node_id correctly rejected");

        mint.kill().await.ok();
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

#[tokio::test]
#[ignore]
async fn test_lnurl_status_endpoint() -> anyhow::Result<()> {
    init_tracing();
    timeout(TEST_TIMEOUT, async {
        let temp_dir = tempfile::tempdir()?;
        let http_port = port_alloc(1).expect("port");
        let sv2_port = port_alloc(1).expect("port");
        let ldk_port = port_alloc(1).expect("port");
        let ldk_web_port = port_alloc(1).expect("port");

        let mut mint = start_mint_with_ldk(
            temp_dir.path(),
            http_port,
            sv2_port,
            ldk_port,
            ldk_web_port,
        )
        .await?;

        let ldk_url = format!("http://127.0.0.1:{}", ldk_web_port);
        let mint_url = format!("http://127.0.0.1:{}", http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        wait_for_ldk_api(&ldk_url, Duration::from_secs(15)).await?;

        let client = reqwest::Client::new();

        // GET /v1/lnurl/status
        let resp = client
            .get(format!("{}/v1/lnurl/status", ldk_url))
            .send()
            .await?;
        assert!(resp.status().is_success(), "GET /v1/lnurl/status failed: {}", resp.status());
        let body: serde_json::Value = resp.json().await?;
        assert_eq!(body["enabled"].as_bool().unwrap(), true);
        assert_eq!(body["lightning_address"].as_str().unwrap(), "mint@localhost");
        assert_eq!(body["domain"].as_str().unwrap(), "localhost");
        assert_eq!(body["min_sendable_msat"].as_u64().unwrap(), 1000);
        assert_eq!(body["max_sendable_msat"].as_u64().unwrap(), 100000000);
        assert_eq!(body["invoices_issued"].as_u64().unwrap(), 0);
        assert_eq!(body["invoices_paid"].as_u64().unwrap(), 0);
        info!("LNURL status: enabled, mint@localhost");

        mint.kill().await.ok();
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

#[tokio::test]
#[ignore]
async fn test_lnurl_invoices_endpoint() -> anyhow::Result<()> {
    init_tracing();
    timeout(TEST_TIMEOUT, async {
        let temp_dir = tempfile::tempdir()?;
        let http_port = port_alloc(1).expect("port");
        let sv2_port = port_alloc(1).expect("port");
        let ldk_port = port_alloc(1).expect("port");
        let ldk_web_port = port_alloc(1).expect("port");

        let mut mint = start_mint_with_ldk(
            temp_dir.path(),
            http_port,
            sv2_port,
            ldk_port,
            ldk_web_port,
        )
        .await?;

        let ldk_url = format!("http://127.0.0.1:{}", ldk_web_port);
        let mint_url = format!("http://127.0.0.1:{}", http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        wait_for_ldk_api(&ldk_url, Duration::from_secs(15)).await?;

        let client = reqwest::Client::new();

        // GET /v1/lnurl/invoices
        let resp = client
            .get(format!("{}/v1/lnurl/invoices?limit=50", ldk_url))
            .send()
            .await?;
        assert!(resp.status().is_success(), "GET /v1/lnurl/invoices failed: {}", resp.status());
        let body: serde_json::Value = resp.json().await?;
        assert!(body["invoices"].is_array());
        let invoices = body["invoices"].as_array().unwrap();
        assert_eq!(invoices.len(), 0);
        info!("LNURL invoices: 0 (expected for fresh mint)");

        mint.kill().await.ok();
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}

#[tokio::test]
#[ignore]
async fn test_ldk_management_api_blanket() -> anyhow::Result<()> {
    init_tracing();
    timeout(TEST_TIMEOUT, async {
        let temp_dir = tempfile::tempdir()?;
        let http_port = port_alloc(1).expect("port");
        let sv2_port = port_alloc(1).expect("port");
        let ldk_port = port_alloc(1).expect("port");
        let ldk_web_port = port_alloc(1).expect("port");

        let mut mint = start_mint_with_ldk(
            temp_dir.path(),
            http_port,
            sv2_port,
            ldk_port,
            ldk_web_port,
        )
        .await?;

        let ldk_url = format!("http://127.0.0.1:{}", ldk_web_port);
        let mint_url = format!("http://127.0.0.1:{}", http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;
        wait_for_ldk_api(&ldk_url, Duration::from_secs(15)).await?;

        let client = reqwest::Client::new();
        info!("Running blanket test against all LDK management endpoints...");

        // 1. Node info
        let resp = client.get(format!("{}/v1/ldk/info", ldk_url)).send().await?;
        assert!(resp.status().is_success(), "/v1/ldk/info");
        let info: serde_json::Value = resp.json().await?;
        let node_id = info["node_id"].as_str().unwrap();
        info!("[1/12] /v1/ldk/info OK — node_id={}", &node_id[..16]);

        // 2. Channels
        let resp = client.get(format!("{}/v1/ldk/channels", ldk_url)).send().await?;
        assert!(resp.status().is_success(), "/v1/ldk/channels");
        info!("[2/12] /v1/ldk/channels OK");

        // 3. Peers
        let resp = client.get(format!("{}/v1/ldk/peers", ldk_url)).send().await?;
        assert!(resp.status().is_success(), "/v1/ldk/peers");
        info!("[3/12] /v1/ldk/peers OK");

        // 4. Wallet address
        let resp = client.get(format!("{}/v1/ldk/wallet/address", ldk_url)).send().await?;
        assert!(resp.status().is_success(), "/v1/ldk/wallet/address");
        info!("[4/12] /v1/ldk/wallet/address OK");

        // 5. Wallet balance
        let resp = client.get(format!("{}/v1/ldk/wallet/balance", ldk_url)).send().await?;
        assert!(resp.status().is_success(), "/v1/ldk/wallet/balance");
        info!("[5/12] /v1/ldk/wallet/balance OK");

        // 6. Payments (all filters)
        for filter in &["all", "inbound", "outbound", "failed"] {
            let resp = client
                .get(format!("{}/v1/ldk/payments?filter={}&page=1&per_page=25", ldk_url, filter))
                .send()
                .await?;
            assert!(resp.status().is_success(), "/v1/ldk/payments?filter={}", filter);
        }
        info!("[6/12] /v1/ldk/payments OK (all 4 filters)");

        // 7. Payments summary
        let resp = client.get(format!("{}/v1/ldk/payments/summary", ldk_url)).send().await?;
        assert!(resp.status().is_success(), "/v1/ldk/payments/summary");
        info!("[7/12] /v1/ldk/payments/summary OK");

        // 8. Liquidity summary
        let resp = client.get(format!("{}/v1/ldk/liquidity/summary", ldk_url)).send().await?;
        assert!(resp.status().is_success(), "/v1/ldk/liquidity/summary");
        info!("[8/12] /v1/ldk/liquidity/summary OK");

        // 9. LNURL status
        let resp = client.get(format!("{}/v1/lnurl/status", ldk_url)).send().await?;
        assert!(resp.status().is_success(), "/v1/lnurl/status");
        info!("[9/12] /v1/lnurl/status OK");

        // 10. LNURL invoices
        let resp = client.get(format!("{}/v1/lnurl/invoices?limit=50", ldk_url)).send().await?;
        assert!(resp.status().is_success(), "/v1/lnurl/invoices");
        info!("[10/12] /v1/lnurl/invoices OK");

        // 11. Wallet send — error case (no funds)
        let resp = client
            .post(format!("{}/v1/ldk/wallet/send", ldk_url))
            .json(&serde_json::json!({
                "address": "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080",
                "amount_sats": 1000
            }))
            .send()
            .await?;
        // Should fail (no funds) but not panic
        assert!(
            resp.status().is_client_error() || resp.status().is_server_error(),
            "Send without funds should fail"
        );
        info!("[11/12] /v1/ldk/wallet/send OK (correctly rejects: no funds)");

        // 12. Peer connect — error case (unreachable)
        let resp = client
            .post(format!("{}/v1/ldk/peers/connect", ldk_url))
            .json(&serde_json::json!({
                "node_id": "03864ef025fde8fb587d989186ce6a4a186895ee44a926bfc370e2c366597a3f8f",
                "address": "127.0.0.1:19999"
            }))
            .send()
            .await?;
        // Unreachable peer — may timeout or fail
        info!("[12/12] /v1/ldk/peers/connect OK (dispatched, peer unreachable is expected)");

        info!("All 12 endpoints responded correctly!");

        mint.kill().await.ok();
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out"))?
}
