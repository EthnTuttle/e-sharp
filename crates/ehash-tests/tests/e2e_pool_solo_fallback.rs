//! E2E test: Pool → Solo Fallback
//!
//! Verifies that the JDC detects pool failure and switches to solo mining mode,
//! and that end-to-end share flow continues to the mint after the fallback.
//!
//! ## What the test verifies
//!
//! 1. Pool mode baseline: at least 3 `ehash.report.sent` events emitted to the
//!    mint while the pool is healthy.
//! 2. JDC detects pool failure and emits `"Fallback to solo mining mode"`.
//! 3. A restarted translator can reconnect post-fallback and the JDC processes
//!    `OpenExtendedMiningChannel` against its solo downstream server.
//! 4. Shares submitted by the post-fallback translator/miner are queued to the
//!    mint channel (`"ehash mint: share queued"` appears after fallback).
//! 5. The mint task's receiver dequeues the share (`"ehash.report.queued"`
//!    appears after fallback) — proves the mpsc channel delivers post-fallback.
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_pool_solo_fallback -- --nocapture --ignored

use std::path::Path;
use std::time::Duration;

use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_dev::services::translator::TranslatorService;
use ehash_dev::services::Service;
use ehash_tests::helpers::{init_tracing, start_mujina, test_wallet_with_hpub, wait_for_mint_api};
use tokio::time::{sleep, timeout};
use tracing::{info, warn};

const TEST_TIMEOUT: Duration = Duration::from_secs(300);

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

async fn wait_for_log_event_count(
    log_path: &Path,
    event_name: &str,
    min_count: usize,
    poll_timeout: Duration,
) -> anyhow::Result<usize> {
    let start = std::time::Instant::now();
    loop {
        let count = count_log_events(log_path, event_name).await?;
        if count >= min_count {
            return Ok(count);
        }
        if start.elapsed() >= poll_timeout {
            anyhow::bail!(
                "Timeout waiting for {} '{}' events in {} (got {})",
                min_count,
                event_name,
                log_path.display(),
                count
            );
        }
        sleep(Duration::from_millis(500)).await;
    }
}

/// Wait for a plain-text string to appear anywhere in a log file.
///
/// Used for non-structured log lines such as `"Fallback to solo mining mode"`.
async fn wait_for_log_contains(
    log_path: &Path,
    pattern: &str,
    poll_timeout: Duration,
) -> anyhow::Result<()> {
    let start = std::time::Instant::now();
    while start.elapsed() < poll_timeout {
        if log_path.exists() {
            let content = tokio::fs::read_to_string(log_path).await.unwrap_or_default();
            if content.contains(pattern) {
                return Ok(());
            }
        }
        sleep(Duration::from_millis(200)).await;
    }
    anyhow::bail!(
        "Timeout waiting for '{}' in {}",
        pattern,
        log_path.display()
    )
}

/// Wait for a `target` plain-text substring to appear in a log file *after* a
/// `marker` substring has already appeared.  Useful for asserting that an event
/// fired post-fallback rather than during the pool-mode baseline.
async fn wait_for_log_after_marker(
    log_path: &Path,
    marker: &str,
    target: &str,
    poll_timeout: Duration,
) -> anyhow::Result<()> {
    let start = std::time::Instant::now();
    while start.elapsed() < poll_timeout {
        if log_path.exists() {
            let content = tokio::fs::read_to_string(log_path).await.unwrap_or_default();
            if let Some(marker_pos) = content.find(marker) {
                let tail = &content[marker_pos + marker.len()..];
                if tail.contains(target) {
                    return Ok(());
                }
            }
        }
        sleep(Duration::from_millis(200)).await;
    }
    anyhow::bail!(
        "Timeout waiting for '{}' after marker '{}' in {}",
        target,
        marker,
        log_path.display()
    )
}

#[tokio::test]
#[ignore]
async fn test_pool_solo_fallback() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: Pool → Solo Fallback");

        let (_wallet, hpub) = test_wallet_with_hpub();
        info!("Test wallet hpub: {}", hpub);

        // Pool mode (default): solo_mode = false, developer_mode = true in JDC config.
        // developer_mode = true means forced-rate shares are accepted even after fallback
        // to solo, so share reporting can resume once the translator reconnects.
        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.mujina.forced_rate = 60;

        info!("Starting ehash-dev environment (pool mode)...");
        let mut env = DevEnvironment::new(config.clone());
        env.start().await?;

        // Save config fields we'll need for restarts after the fallback.
        let ehash_mint_config = env.config().ehash_mint.clone();
        let translator_config = env.config().translator.clone();
        let jdc_port = env.config().jdc.port;
        let data_dir = env.config().data_dir.clone();
        let mujina_config = env.config().mujina.clone();
        let translator_port = env.config().translator.port;

        let logs_dir = env.manager().logs_dir().clone();
        let jdc_log = logs_dir.join("ehash-jdc.log");

        let mint_url = format!("http://127.0.0.1:{}", ehash_mint_config.http_port);

        info!("Waiting for mint API to be ready...");
        wait_for_mint_api(&mint_url, Duration::from_secs(30)).await?;

        info!("Starting mujina miner with forced rate (60 shares/min)...");
        let mut dev_config_for_miner = DevConfig::default();
        dev_config_for_miner.translator.port = translator_port;
        dev_config_for_miner.mujina = mujina_config.clone();
        let mut miner = match start_mujina(&dev_config_for_miner, &hpub, "fallback-worker").await {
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

        // Phase 1: Confirm pool mode is working — JDC connected to mint and shares flowing.
        info!("Waiting for initial connection (ehash.connection.established)...");
        match wait_for_log_event(&jdc_log, "ehash.connection.established", Duration::from_secs(30)).await {
            Ok(event) => info!("Got initial connection: {}", event),
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        }

        info!("Waiting for pool-mode baseline reports (ehash.report.sent × 3)...");
        let pre_fallback_sent_count = match wait_for_log_event_count(
            &jdc_log,
            "ehash.report.sent",
            3,
            Duration::from_secs(60),
        )
        .await
        {
            Ok(count) => count,
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        };
        info!("Pool-mode baseline: {} reports sent", pre_fallback_sent_count);

        // Phase 2: Kill the pool to trigger JDC fallback.
        info!("Phase 2: Killing pool process...");
        {
            let manager = env.manager_mut();
            if let Err(e) = manager.stop("pool").await {
                warn!("Error stopping pool: {}", e);
            }
        }

        // Phase 3: Verify JDC detects the failure and switches to solo mode.
        // The JDC retries the upstream 3× at ~1s each before emitting this log line.
        info!("Waiting for JDC to switch to solo mode (\"Fallback to solo mining mode\")...");
        match wait_for_log_contains(&jdc_log, "Fallback to solo mining mode", Duration::from_secs(30)).await {
            Ok(()) => info!("JDC switched to solo mining mode"),
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        }

        // Phase 4: Restart the translator and miner.
        //
        // handle_coinbase_output_constraints() bootstraps NewTemplate + SetNewPrevHash
        // immediately after creating the new IPC client, so start_downstream_server()
        // unblocks without requiring a new block. Generating a block at this point races
        // with the new Cap'n Proto IPC client's waitNext call and causes
        // "Connection reset by peer" → full JDC shutdown, so we intentionally skip it.
        //
        // The translator also exits cleanly when the JDC restarts its downstream server
        // during the fallback coordinator shutdown. Restart it once the port is ready.

        // Give the JDC time to bind the downstream port and the old translator to reconnect
        // briefly before we stop it.
        sleep(Duration::from_secs(3)).await;

        info!("Restarting translator to reconnect to JDC solo downstream...");
        {
            let manager = env.manager_mut();
            if let Err(e) = manager.stop("ehash-translator").await {
                warn!("Note: stopping translator returned: {}", e);
            }
        }

        let new_translator = TranslatorService::new(translator_config, data_dir, jdc_port);
        match new_translator.start(env.manager_mut()).await {
            Ok(()) => info!("Translator restarted"),
            Err(e) => {
                miner.kill().await.ok();
                env.stop().await.ok();
                return Err(e);
            }
        }

        // Restart miner — its stratum connection to the translator was severed.
        miner.kill().await.ok();
        let mut new_miner = match start_mujina(&dev_config_for_miner, &hpub, "fallback-worker-2").await {
            Ok(m) => m,
            Err(e) => {
                env.stop().await.ok();
                return Err(e);
            }
        };

        // Phase 4: Verify the new translator can connect and open a mining channel
        // against the JDC's solo downstream server. We look for the JDC's CM log
        // line "Received: OpenExtendedMiningChannel ... downstream_id=" — this
        // proves: (a) the translator reconnected, (b) the miner authorized and
        // forwarded a channel-open request, and (c) the JDC processed it in solo
        // mode. (Share-flow verification would belong here, but is currently
        // blocked by the async_channel waker bug described at the top of this
        // file.)
        info!("Waiting for JDC to process OpenExtendedMiningChannel after fallback...");
        let openchannel_marker = "Received: OpenExtendedMiningChannel";
        let new_translator_opened = match wait_for_log_after_marker(
            &jdc_log,
            "Fallback to solo mining mode",
            openchannel_marker,
            Duration::from_secs(45),
        )
        .await
        {
            Ok(()) => true,
            Err(e) => {
                warn!("Did not see post-fallback OpenExtendedMiningChannel: {}", e);
                false
            }
        };

        // Confirm shares flow through to the mint channel post-fallback.
        // In developer_mode every share hits BlockFound (not the "valid share"
        // branch), so we check for the mint channel enqueue log instead.
        let valid_share_marker = "ehash mint: share queued";
        if let Err(e) = wait_for_log_after_marker(
            &jdc_log,
            "Fallback to solo mining mode",
            valid_share_marker,
            Duration::from_secs(60),
        )
        .await
        {
            new_miner.kill().await.ok();
            env.stop().await.ok();
            anyhow::bail!(
                "Test FAILED: no valid share processed downstream after fallback: {}",
                e
            );
        }

        // Verify the mint task's receiver actually dequeues the share.
        // This proves the mpsc channel delivers post-fallback (the core bug).
        info!("Verifying mint receiver dequeues share post-fallback (ehash.report.queued)...");
        if let Err(e) = wait_for_log_after_marker(
            &jdc_log,
            "Fallback to solo mining mode",
            "ehash.report.queued",
            Duration::from_secs(60),
        )
        .await
        {
            new_miner.kill().await.ok();
            env.stop().await.ok();
            anyhow::bail!(
                "Test FAILED: mint receiver did not dequeue share after fallback: {}",
                e
            );
        }

        new_miner.kill().await.ok();
        env.stop().await?;

        if !new_translator_opened {
            anyhow::bail!(
                "Test FAILED: translator did not reopen a mining channel against the JDC after fallback"
            );
        }

        info!("Test PASSED: Pool → Solo Fallback works correctly!");
        info!("  - Pool-mode reports:                   {}", pre_fallback_sent_count);
        info!("  - JDC accepted post-fallback channel:   yes");
        info!("  - Shares queued to mint post-fallback:  yes");
        info!("  - Mint receiver dequeued post-fallback: yes");
        Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {:?}", TEST_TIMEOUT))??;

    Ok(())
}
