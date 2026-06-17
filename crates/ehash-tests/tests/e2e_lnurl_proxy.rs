//! E2E test: LNURL proxy → Iroh → mint → LDK invoice generation
//!
//! This test:
//! 1. Starts the full ehash-dev environment with LDK enabled
//! 2. Waits for the mint's Iroh endpoint to publish its NodeId
//! 3. Starts the ehash-lnurl-proxy binary pointing at the mint
//! 4. Verifies the LNURL-pay discovery endpoint returns valid LUD-06 JSON
//! 5. Verifies the callback endpoint generates a real BOLT11 invoice via Iroh RPC
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_lnurl_proxy -- --nocapture --ignored

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{init_tracing, wait_for_mint_api};
use tokio::process::{Child, Command};
use tokio::time::{sleep, timeout};
use tracing::info;

const TEST_TIMEOUT: Duration = Duration::from_secs(180);
const PROXY_PORT: u16 = 13080;
const PROXY_NAME: &str = "mint";
const PROXY_DOMAIN: &str = "localhost";

/// Wait for a file to appear on disk.
async fn wait_for_file(path: &PathBuf, deadline: Duration) -> Result<String> {
    let start = std::time::Instant::now();
    while start.elapsed() < deadline {
        if let Ok(content) = tokio::fs::read_to_string(path).await {
            if !content.is_empty() {
                return Ok(content.trim().to_string());
            }
        }
        sleep(Duration::from_millis(200)).await;
    }
    anyhow::bail!("Timeout waiting for file: {}", path.display())
}

/// Wait for a HTTP endpoint to return 200.
async fn wait_for_http(url: &str, deadline: Duration) -> Result<()> {
    let client = reqwest::Client::new();
    let start = std::time::Instant::now();
    while start.elapsed() < deadline {
        if let Ok(resp) = client.get(url).send().await {
            if resp.status().is_success() {
                return Ok(());
            }
        }
        sleep(Duration::from_millis(300)).await;
    }
    anyhow::bail!("Timeout waiting for HTTP at {}", url)
}

/// Start the ehash-lnurl-proxy binary with a generated config.
async fn start_proxy(data_dir: &PathBuf, mint_node_id: &str) -> Result<Child> {
    let config_content = format!(
        r#"mint_endpoint_id = "{mint_node_id}"
domain = "{PROXY_DOMAIN}"
name = "{PROXY_NAME}"
listen_addr = "127.0.0.1:{PROXY_PORT}"
min_sendable_msat = 1000
max_sendable_msat = 10000000000
comment_allowed = 200
"#
    );

    let config_path = data_dir.join("lnurl-proxy.toml");
    tokio::fs::write(&config_path, &config_content).await?;

    let bin = find_proxy_binary();
    info!("Starting ehash-lnurl-proxy: {}", bin);

    let child = Command::new(&bin)
        .arg(config_path.to_string_lossy().as_ref())
        .env("RUST_LOG", "info,ehash_lnurl_proxy=debug")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .with_context(|| format!("spawning {}", bin))?;

    Ok(child)
}

fn find_proxy_binary() -> String {
    let workspace_root = std::env::current_dir().unwrap_or_default();
    let paths = [
        workspace_root.join("target/release/ehash-lnurl-proxy"),
        workspace_root.join("target/debug/ehash-lnurl-proxy"),
    ];
    for p in &paths {
        if p.exists() {
            return p.to_string_lossy().to_string();
        }
    }
    "ehash-lnurl-proxy".to_string()
}

/// E2E: LNURL proxy connects to mint via Iroh and generates real invoices.
#[tokio::test]
#[ignore]
async fn test_lnurl_proxy_generates_invoice_via_iroh() -> Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: LNURL proxy → Iroh → mint");

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.mujina.forced_rate = 0;
        config.mujina.threads = 0;

        info!("Starting ehash-dev environment (with LDK)...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
        wait_for_mint_api(&mint_url, Duration::from_secs(60)).await?;
        info!("Mint API ready");

        // Wait for the mint's Iroh endpoint to write its NodeId
        let node_id_path = env.config().data_dir.join("iroh.node_id");
        let mint_node_id = wait_for_file(&node_id_path, Duration::from_secs(30)).await
            .context("waiting for mint's iroh.node_id")?;
        info!("Mint Iroh NodeId: {}", mint_node_id);

        // Start the LNURL proxy
        let mut proxy = start_proxy(&env.config().data_dir, &mint_node_id).await?;
        let proxy_base = format!("http://127.0.0.1:{PROXY_PORT}");

        // Wait for proxy to be ready
        wait_for_http(&format!("{proxy_base}/health"), Duration::from_secs(30)).await
            .context("waiting for proxy health endpoint")?;
        info!("LNURL proxy is ready");

        // Test 1: LUD-16 well-known endpoint
        let client = reqwest::Client::new();
        let wellknown_url = format!("{proxy_base}/.well-known/lnurlp/{PROXY_NAME}");
        let resp = client.get(&wellknown_url).send().await?;
        assert_eq!(resp.status(), 200, "well-known should return 200");

        let pay_resp: serde_json::Value = resp.json().await?;
        assert_eq!(pay_resp["tag"], "payRequest");
        assert_eq!(pay_resp["minSendable"], 1000);
        assert_eq!(pay_resp["maxSendable"], 10_000_000_000u64);
        assert_eq!(pay_resp["commentAllowed"], 200);
        assert!(
            pay_resp["callback"].as_str().unwrap().contains("/lnurlp/callback/"),
            "callback URL should contain the expected path"
        );
        info!("LUD-16 well-known response valid");

        // Test 2: Callback generates a real BOLT11 invoice
        let callback_url = format!("{proxy_base}/lnurlp/callback/{PROXY_NAME}?amount=50000");
        let resp = client.get(&callback_url).send().await?;
        let status = resp.status();
        let body: serde_json::Value = resp.json().await?;

        assert_eq!(status, 200, "callback should return 200, got: {:?}", body);
        let bolt11 = body["pr"].as_str().expect("response should have 'pr' field");
        assert!(
            bolt11.starts_with("lnbcrt") || bolt11.starts_with("lnbc"),
            "invoice should be a valid BOLT11 string, got: {}",
            &bolt11[..bolt11.len().min(20)]
        );
        assert!(
            body["verify"].as_str().is_some(),
            "response should include a verify URL"
        );
        info!("BOLT11 invoice generated: {}...", &bolt11[..bolt11.len().min(40)]);

        // Test 3: Verify endpoint returns unsettled for a fresh invoice
        let verify_url = body["verify"].as_str().unwrap();
        let resp = client.get(verify_url).send().await?;
        assert_eq!(resp.status(), 200);
        let verify_body: serde_json::Value = resp.json().await?;
        assert_eq!(verify_body["settled"], false, "fresh invoice should not be settled");
        info!("Verify endpoint confirms payment not yet settled");

        // Test 4: Unknown user returns 404
        let bad_url = format!("{proxy_base}/.well-known/lnurlp/nobody");
        let resp = client.get(&bad_url).send().await?;
        assert_eq!(resp.status(), 404);
        info!("Unknown user correctly returns 404");

        // Cleanup
        proxy.kill().await.ok();
        env.stop().await.ok();

        info!("E2E test passed: LNURL proxy generates real invoices via Iroh");
        Ok(())
    })
    .await?
}
