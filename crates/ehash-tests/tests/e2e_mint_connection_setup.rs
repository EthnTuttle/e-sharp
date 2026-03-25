//! E2E test: MintConnectionSetup message exchange
//!
//! This test verifies that after the Noise handshake, the mint sends a
//! `MintConnectionSetup` message to the JDC containing a valid coinbase
//! scriptPubKey, and the JDC successfully receives and processes it.
//!
//! Verification is done by scanning the structured JSON log output from
//! both services for the expected `ehash.setup.sent` and `ehash.setup.received`
//! events.

use std::time::Duration;

use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::init_tracing;
use tokio::time::{sleep, timeout};
use tracing::info;

/// Timeout for the entire test.
const TEST_TIMEOUT: Duration = Duration::from_secs(90);

/// Polls a log file for a JSON event matching the given event name.
/// Returns the parsed event value when found, or errors on timeout.
async fn wait_for_log_event(
    log_path: &std::path::Path,
    event_name: &str,
    poll_timeout: Duration,
) -> anyhow::Result<serde_json::Value> {
    let start = std::time::Instant::now();

    while start.elapsed() < poll_timeout {
        if log_path.exists() {
            let content = tokio::fs::read_to_string(log_path).await.unwrap_or_default();
            for line in content.lines() {
                // Look for lines containing JSON with the target event name
                if !line.contains(event_name) {
                    continue;
                }
                // Extract JSON from the log line (tracing format: "... {json}")
                if let Some(json_start) = line.rfind('{') {
                    let json_str = &line[json_start..];
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) {
                        if val.get("event").and_then(|v| v.as_str()) == Some(event_name) {
                            return Ok(val);
                        }
                    }
                }
            }
        }
        sleep(Duration::from_millis(200)).await;
    }

    anyhow::bail!(
        "Timeout waiting for log event '{}' in {}",
        event_name,
        log_path.display()
    )
}

/// E2E test: verify MintConnectionSetup is sent by mint and received by JDC.
///
/// This test requires the following binaries in PATH:
/// - bitcoin-node, pool_sv2, jd_server, ehash-jdc, ehash-translator, ehash-mint
///
/// Run with: cargo test -p ehash-tests --test e2e_mint_connection_setup -- --nocapture
#[tokio::test]
#[ignore] // Requires full environment — run explicitly with --ignored
async fn test_mint_connection_setup_exchange() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: MintConnectionSetup message exchange");

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;

        let logs_dir = config.logs_dir();

        info!("Starting ehash-dev environment...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let mint_log = logs_dir.join("ehash-mint.log");
        let jdc_log = logs_dir.join("ehash-jdc.log");

        info!("Waiting for ehash.setup.sent from mint (log: {})", mint_log.display());
        let sent_event = wait_for_log_event(&mint_log, "ehash.setup.sent", Duration::from_secs(60)).await?;
        info!("Got ehash.setup.sent: {}", sent_event);

        let script_len = sent_event
            .get("script_len")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| anyhow::anyhow!("Missing script_len in ehash.setup.sent event"))?;

        // Valid scriptPubKey must be P2WPKH (22 bytes) or P2TR (34 bytes)
        assert!(
            script_len == 22 || script_len == 34,
            "Expected P2WPKH (22) or P2TR (34) script, got {}",
            script_len
        );
        info!("Mint sent coinbase script of {} bytes", script_len);

        info!("Waiting for ehash.setup.received from JDC (log: {})", jdc_log.display());
        let recv_event = wait_for_log_event(&jdc_log, "ehash.setup.received", Duration::from_secs(30)).await?;
        info!("Got ehash.setup.received: {}", recv_event);

        let recv_script_len = recv_event
            .get("script_len")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| anyhow::anyhow!("Missing script_len in ehash.setup.received event"))?;

        assert_eq!(
            script_len, recv_script_len,
            "Mint sent {} bytes but JDC received {} bytes",
            script_len, recv_script_len
        );

        info!(
            "MintConnectionSetup exchange verified: {} byte script sent and received",
            script_len
        );

        anyhow::Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {:?}", TEST_TIMEOUT))??;

    Ok(())
}
