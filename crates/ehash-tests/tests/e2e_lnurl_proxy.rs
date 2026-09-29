//! E2E test: LNURL proxy → Iroh → mint → LDK invoice generation
//!
//! This test:
//! 1. Starts the full ehash-dev environment with LDK enabled
//! 2. Waits for the mint's Iroh endpoint to publish its NodeId
//! 3. Starts the ehash-lnurl-proxy binary pointing at the mint
//! 4. Verifies the LNURL-pay discovery endpoint returns valid LUD-06 JSON
//! 5. Verifies an unpaired proxy is rejected with a clear "not admitted" error
//! 6. Pairs a proxy with a one-time token (persistent Iroh key) and verifies the
//!    callback endpoint generates a real BOLT11 invoice via Iroh RPC
//! 7. Restarts the paired proxy without a token and verifies it is still admitted
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_lnurl_proxy -- --nocapture --ignored

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use ehash_dev::config::DevConfig;
use ehash_dev::test_keys::TEST_IROH_PAIR_TOKEN_SECRET;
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

/// Mint a one-time Iroh pair token via the mint's operator HTTP endpoint.
///
/// The route requires the operator secret; first confirm that a request
/// without it is refused.
async fn mint_pair_token(mint_url: &str) -> Result<String> {
    let url = format!("{mint_url}/v1/iroh/pair-token");
    let client = reqwest::Client::new();
    let unauthenticated = client.post(&url).send().await?.status();
    anyhow::ensure!(
        unauthenticated == reqwest::StatusCode::UNAUTHORIZED,
        "pair-token without the operator secret returned {unauthenticated}, expected 401"
    );
    let wrong = client
        .post(&url)
        .bearer_auth("not-the-secret")
        .send()
        .await?
        .status();
    anyhow::ensure!(
        wrong == reqwest::StatusCode::UNAUTHORIZED,
        "pair-token with a wrong secret returned {wrong}, expected 401"
    );

    let resp: serde_json::Value = client
        .post(&url)
        .bearer_auth(TEST_IROH_PAIR_TOKEN_SECRET)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    resp["pair_token"]
        .as_str()
        .map(str::to_string)
        .context("pair-token response missing pair_token")
}

/// Start the ehash-lnurl-proxy binary with a generated config.
///
/// `iroh_dir` gives the proxy a persistent Iroh key; `pair_token` makes it pair
/// with the mint at startup.
async fn start_proxy(
    data_dir: &Path,
    mint_node_id: &str,
    iroh_dir: Option<&Path>,
    pair_token: Option<&str>,
) -> Result<Child> {
    let mut config_content = format!(
        r#"mint_endpoint_id = "{mint_node_id}"
domain = "{PROXY_DOMAIN}"
name = "{PROXY_NAME}"
listen_addr = "127.0.0.1:{PROXY_PORT}"
min_sendable_msat = 1000
max_sendable_msat = 10000000000
comment_allowed = 200
"#
    );
    if let Some(dir) = iroh_dir {
        config_content.push_str(&format!("iroh_config_dir = \"{}\"\n", dir.display()));
    }
    if let Some(token) = pair_token {
        config_content.push_str(&format!("pair_token = \"{token}\"\n"));
    }

    let config_path = data_dir.join("lnurl-proxy.toml");
    tokio::fs::write(&config_path, &config_content).await?;

    let bin = find_proxy_binary();
    info!("Starting ehash-lnurl-proxy: {}", bin);

    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir.join("lnurl-proxy.log"))?;
    let child = Command::new(&bin)
        .arg(config_path.to_string_lossy().as_ref())
        .env("RUST_LOG", "info,ehash_lnurl_proxy=debug")
        .stdout(log.try_clone()?)
        .stderr(log)
        .kill_on_drop(true)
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

        let data_dir = env.config().data_dir.clone();
        let proxy_base = format!("http://127.0.0.1:{PROXY_PORT}");
        let client = reqwest::Client::new();
        let callback_url = format!("{proxy_base}/lnurlp/callback/{PROXY_NAME}?amount=50000");

        // Test 0: an unpaired proxy (ephemeral key, no token) is rejected by
        // the mint's admission gate, and the proxy reports that clearly.
        let mut unpaired = start_proxy(&data_dir, &mint_node_id, None, None).await?;
        wait_for_http(&format!("{proxy_base}/health"), Duration::from_secs(30)).await
            .context("waiting for unpaired proxy health endpoint")?;
        let resp = client.get(&callback_url).send().await?;
        let status = resp.status();
        let body: serde_json::Value = resp.json().await?;
        assert_eq!(status, 503, "unpaired callback should be 503, got: {body:?}");
        let reason = body["reason"].as_str().unwrap_or_default();
        assert!(
            reason.contains("not admitted"),
            "unpaired callback should report 'not admitted', got: {body:?}"
        );
        let health: serde_json::Value =
            client.get(format!("{proxy_base}/health")).send().await?.json().await?;
        assert_eq!(health["admitted"], false, "unpaired health: {health:?}");
        unpaired.kill().await.ok();
        info!("Unpaired proxy correctly rejected as not admitted");

        // Start the LNURL proxy with a persistent key and a fresh pair token
        let iroh_dir = data_dir.join("lnurl-proxy");
        let pair_token = mint_pair_token(&mint_url).await?;
        let mut proxy =
            start_proxy(&data_dir, &mint_node_id, Some(&iroh_dir), Some(&pair_token)).await?;

        // Wait for proxy to be ready
        wait_for_http(&format!("{proxy_base}/health"), Duration::from_secs(30)).await
            .context("waiting for proxy health endpoint")?;
        info!("LNURL proxy is ready");
        let health: serde_json::Value =
            client.get(format!("{proxy_base}/health")).send().await?.json().await?;
        assert_eq!(health["admitted"], true, "paired health: {health:?}");

        // Test 1: LUD-16 well-known endpoint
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

        // Test 3: Verify endpoint returns unsettled for a fresh invoice.
        // The advertised URL uses https://{domain}; hit the local listener.
        let verify_url = body["verify"]
            .as_str()
            .unwrap()
            .replacen(&format!("https://{PROXY_DOMAIN}"), &proxy_base, 1);
        let resp = client.get(&verify_url).send().await?;
        assert_eq!(resp.status(), 200);
        let verify_body: serde_json::Value = resp.json().await?;
        assert_eq!(verify_body["settled"], false, "fresh invoice should not be settled");
        info!("Verify endpoint confirms payment not yet settled");

        // Test 4: Unknown user returns 404
        let bad_url = format!("{proxy_base}/.well-known/lnurlp/nobody");
        let resp = client.get(&bad_url).send().await?;
        assert_eq!(resp.status(), 404);
        info!("Unknown user correctly returns 404");

        // Test 5: restart with the same persistent key and no token — the
        // mint's allowlist entry must still admit the proxy.
        proxy.kill().await.ok();
        let mut proxy = start_proxy(&data_dir, &mint_node_id, Some(&iroh_dir), None).await?;
        wait_for_http(&format!("{proxy_base}/health"), Duration::from_secs(30)).await
            .context("waiting for restarted proxy health endpoint")?;
        let resp = client.get(&callback_url).send().await?;
        let status = resp.status();
        let body: serde_json::Value = resp.json().await?;
        assert_eq!(status, 200, "restarted proxy callback should return 200, got: {body:?}");
        assert!(body["pr"].as_str().is_some(), "restarted proxy should return an invoice");
        info!("Restarted proxy still admitted via persistent key");

        // Cleanup
        proxy.kill().await.ok();
        env.stop().await.ok();

        info!("E2E test passed: LNURL proxy generates real invoices via Iroh");
        Ok(())
    })
    .await?
}
