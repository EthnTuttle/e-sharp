//! E2E test: JDC Disconnect / Reconnect
//!
//! This test verifies that the JDC properly handles disconnection and reconnection
//! to the ehash-mint daemon, and that share reporting resumes correctly after reconnection.
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_jdc_reconnect -- --nocapture --ignored

use std::path::Path;
use std::time::Duration;

use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_dev::services::ehash_mint::EhashMintService;
use ehash_dev::services::Service;
use ehash_tests::helpers::{init_tracing, start_mujina, test_wallet_with_hpub, wait_for_mint_api};
use tokio::time::{sleep, timeout};
use tracing::{info, warn};

const TEST_TIMEOUT: Duration = Duration::from_secs(180);

async fn wait_for_log_event(
    log_path: &Path,
    event_name: &str,
    poll_timeout: Duration,
) -> anyhow::Result<serde_json::Value> {
    let start = std::time::Instant::now();

    while start.elapsed() < poll_timeout {
        if log_path.exists() {
            let content = tokio::fs::read_to_string(log_path).await.unwrap_or_default();
            for line in content.lines() {
                if !line.contains(event_name) {
                    continue;
                }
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

async fn count_log_events(log_path: &Path, event_name: &str) -> anyhow::Result<usize> {
    if !log_path.exists() {
        return Ok(0);
    }
    let content = tokio::fs::read_to_string(log_path).await.unwrap_or_default();
    let mut count = 0;
    for line in content.lines() {
        if !line.contains(event_name) {
            continue;
        }
        if let Some(json_start) = line.rfind('{') {
            let json_str = &line[json_start..];
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) {
                if val.get("event").and_then(|v| v.as_str()) == Some(event_name) {
                    count += 1;
                }
            }
        }
    }
    Ok(count)
}

#[tokio::test]
#[ignore]
async fn test_jdc_disconnect_reconnect() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: JDC Disconnect / Reconnect");

        let (_wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.solo_mode = true;
        config.mujina.forced_rate = 60;

        let ehash_mint_config = config.ehash_mint.clone();
        let bitcoind_config = config.bitcoind.clone();
        let ehash_mint_data_dir = config.data_dir.clone();
        let mujina_config = config.mujina.clone();
        let translator_port = config.translator.port;

        info!("Starting ehash-dev environment (solo mode)...");
        let mut env = DevEnvironment::new(config.clone());
        env.start().await?;

        let logs_dir = env.manager().logs_dir().clone();
        let _mint_log = logs_dir.join("ehash-mint.log");
        let jdc_log = logs_dir.join("ehash-jdc.log");

        let mint_url = format!("http://127.0.0.1:{}", ehash_mint_config.http_port);

        info!("Waiting for mint API to be ready...");
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        info!("Starting mujina miner with forced rate (60 shares/min)...");
        let mut dev_config_for_miner = DevConfig::default();
        dev_config_for_miner.translator.port = translator_port;
        dev_config_for_miner.mujina = mujina_config;
        let mut miner = match start_mujina(&dev_config_for_miner, &hpub, "reconnect-worker").await {
            Ok(m) => m,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        sleep(Duration::from_secs(3)).await;
        info!("Generating kickstart block to trigger mining.notify...");
        if let Err(e) = env.generate_blocks(1).await {
            warn!("Failed to generate kickstart block: {}", e);
            miner.kill().await.ok();
            env.stop().await.ok();
            return Err(e);
        }

        info!("Waiting for initial connection established (ehash.connection.established)...");
        match wait_for_log_event(&jdc_log, "ehash.connection.established", Duration::from_secs(30)).await {
            Ok(event) => info!("Got initial connection: {}", event),
            Err(e) => {
                warn!("Failed to get initial connection event: {}", e);
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        }

        info!("Waiting for initial reports to be sent (ehash.report.sent)...");
        sleep(Duration::from_secs(5)).await;
        let initial_sent_count = count_log_events(&jdc_log, "ehash.report.sent").await?;
        info!("Initial sent count: {}", initial_sent_count);
        if initial_sent_count < 3 {
            miner.kill().await.ok();
            env.stop().await.ok();
            anyhow::bail!("Expected at least 3 initial reports, got {}", initial_sent_count);
        }

        info!("Phase 3: Killing ehash-mint process...");
        {
            let manager = env.manager_mut();
            if let Err(e) = manager.stop("ehash-mint").await {
                warn!("Error stopping ehash-mint: {}", e);
            }
        }

        info!("Waiting for disconnection detection (ehash.connection.failed)...");
        match wait_for_log_event(&jdc_log, "ehash.connection.failed", Duration::from_secs(15)).await {
            Ok(event) => info!("Disconnection detected: {}", event),
            Err(e) => {
                warn!("Failed to get disconnection event: {}", e);
            }
        }

        info!("Waiting for reports to be buffered (ehash.report.buffered)...");
        sleep(Duration::from_secs(2)).await;
        let buffered_count = count_log_events(&jdc_log, "ehash.report.buffered").await?;
        info!("Buffered reports count: {}", buffered_count);
        if buffered_count < 1 {
            warn!("Expected at least 1 buffered report, but got {}", buffered_count);
        }

        let sent_after_kill = count_log_events(&jdc_log, "ehash.report.sent").await?;
        info!("Sent count after kill: {}", sent_after_kill);
        if sent_after_kill > initial_sent_count {
            miner.kill().await.ok();
            env.stop().await.ok();
            anyhow::bail!("New reports were sent after mint was killed!");
        }

        info!("Phase 5: Restarting ehash-mint...");
        let new_mint = EhashMintService::new(
            ehash_mint_config,
            bitcoind_config,
            ehash_mint_data_dir,
        );
        {
            let mut manager = env.manager_mut();
            new_mint.start(&mut manager).await?;
        }

        info!("Waiting for mint API to become ready again...");
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        info!("Waiting for reconnection (ehash.connection.established)...");
        match wait_for_log_event(&jdc_log, "ehash.connection.established", Duration::from_secs(20)).await {
            Ok(event) => info!("Reconnection established: {}", event),
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        }

        info!("Waiting for recovery - new reports sent after reconnection...");
        sleep(Duration::from_secs(5)).await;
        let final_sent_count = count_log_events(&jdc_log, "ehash.report.sent").await?;
        info!("Final sent count: {}", final_sent_count);

        if final_sent_count <= initial_sent_count {
            miner.kill().await.ok();
            env.stop().await.ok();
            anyhow::bail!(
                "Expected new reports after reconnection. Initial: {}, Final: {}",
                initial_sent_count,
                final_sent_count
            );
        }

        info!("Test PASSED: JDC reconnection works correctly!");
        info!("  - Initial reports: {}", initial_sent_count);
        info!("  - Buffered reports: {}", buffered_count);
        info!("  - Final reports: {}", final_sent_count);

        miner.kill().await.ok();
        env.stop().await?;
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {:?}", TEST_TIMEOUT))??;

    Ok(())
}