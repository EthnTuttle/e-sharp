//! Regression test: translator completes the BIP310 SV1 handshake.
//!
//! Locks in the behavior change surfaced by the sv2-apps v0.6.0 / mujina rebase:
//! the rebased mujina implements the BIP310 SV1 handshake and sends
//! `mining.configure` (version-rolling) as its FIRST message, then serializes
//! `mining.subscribe` and `mining.authorize`, blocking on each response before
//! sending the next.
//!
//! Two translator bugs deadlocked this handshake (both fixed):
//!   1. `mining.configure` arriving before the upstream channel was open was
//!      silently queued instead of answered, so the miner blocked forever.
//!   2. In non-aggregated mode the upstream channel open was deferred until
//!      `mining.authorize`, but the `mining.subscribe` response (extranonce)
//!      depends on the channel — so the miner never got a subscribe response and
//!      never sent authorize. The channel now opens on subscribe, and a
//!      per-miner `RegisterChannelPubkey` is emitted on authorize.
//!
//! This test drives a minimal raw SV1 client that mimics mujina's handshake
//! order against the real translator in the dev stack and asserts each step is
//! answered — i.e. the handshake completes rather than timing out.
//!
//! Run with:
//! cargo test -p ehash-tests --test e2e_translator_bip310_handshake -- --ignored --nocapture

use std::time::Duration;

use ehash_dev::config::DevConfig;
use ehash_dev::env::DevEnvironment;
use ehash_tests::helpers::{init_tracing, test_wallet_with_hpub};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::time::{timeout, Instant};
use tracing::{info, warn};

const TEST_TIMEOUT: Duration = Duration::from_secs(120);
/// Per-step response wait. The regressions manifested as ~30s handshake stalls
/// (mujina's subscribe timeout), so a 15s ceiling per step reliably catches them.
const STEP_TIMEOUT: Duration = Duration::from_secs(15);

/// Reads newline-delimited JSON messages from `reader` until one whose `id`
/// matches `expected_id` arrives (skipping unsolicited notifications such as
/// `mining.set_difficulty` / `mining.notify` the server may interleave).
async fn read_response_for_id<R>(
    reader: &mut R,
    expected_id: u64,
    step: &str,
) -> anyhow::Result<serde_json::Value>
where
    R: AsyncBufReadExt + Unpin,
{
    let deadline = Instant::now() + STEP_TIMEOUT;
    loop {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or_else(|| anyhow::anyhow!("timed out waiting for {step} response"))?;

        let mut line = String::new();
        let n = timeout(remaining, reader.read_line(&mut line))
            .await
            .map_err(|_| anyhow::anyhow!("timed out waiting for {step} response"))??;
        if n == 0 {
            anyhow::bail!("translator closed the connection during {step}");
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let val: serde_json::Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                warn!("Skipping non-JSON line during {step}: {line:?} ({e})");
                continue;
            }
        };
        // A response carries a matching numeric `id`; notifications carry `method`.
        if val.get("id").and_then(|v| v.as_u64()) == Some(expected_id) {
            return Ok(val);
        }
    }
}

#[tokio::test]
#[ignore]
async fn test_translator_bip310_handshake_completes() -> anyhow::Result<()> {
    init_tracing();

    timeout(TEST_TIMEOUT, async {
        info!("Starting E2E test: translator BIP310 SV1 handshake");

        // hpub-bearing username, exactly as mujina connects in the other e2e tests.
        let (_wallet, hpub) = test_wallet_with_hpub();
        let username = format!("{hpub}.bip310-worker");

        let mut config = DevConfig::default();
        config.ehash_mint.enabled = true;
        config.solo_mode = true;

        info!("Starting ehash-dev environment (solo mode)...");
        let mut env = DevEnvironment::new(config);
        env.start().await?;

        let translator_port = env.config().translator.port;
        info!("Connecting raw SV1 client to translator on port {translator_port}");

        let run = async {
            let stream = TcpStream::connect(("127.0.0.1", translator_port)).await?;
            let (read_half, mut write_half) = stream.into_split();
            let mut reader = BufReader::new(read_half);

            // 1) mining.configure (version-rolling) — mujina's FIRST message.
            let configure = serde_json::json!({
                "id": 1,
                "method": "mining.configure",
                "params": [["version-rolling"], {"version-rolling.mask": "1fffe000"}]
            });
            write_half
                .write_all(format!("{configure}\n").as_bytes())
                .await?;
            let configure_resp = read_response_for_id(&mut reader, 1, "mining.configure").await?;
            info!("Got mining.configure response: {configure_resp}");
            anyhow::ensure!(
                configure_resp.get("result").is_some_and(|r| !r.is_null()),
                "mining.configure response missing result: {configure_resp}"
            );

            // 2) mining.subscribe — must be answered even though authorize hasn't
            //    been sent yet (regression #2). Response is
            //    [[subscriptions], extranonce1, extranonce2_size].
            let subscribe = serde_json::json!({
                "id": 2,
                "method": "mining.subscribe",
                "params": ["bip310-regression/1.0"]
            });
            write_half
                .write_all(format!("{subscribe}\n").as_bytes())
                .await?;
            let subscribe_resp = read_response_for_id(&mut reader, 2, "mining.subscribe").await?;
            info!("Got mining.subscribe response: {subscribe_resp}");
            let result = subscribe_resp
                .get("result")
                .and_then(|r| r.as_array())
                .ok_or_else(|| {
                    anyhow::anyhow!("subscribe result not an array: {subscribe_resp}")
                })?;
            anyhow::ensure!(
                result.len() >= 3,
                "subscribe result must contain [subs, extranonce1, extranonce2_size]: {subscribe_resp}"
            );
            anyhow::ensure!(
                result[1].as_str().is_some_and(|s| !s.is_empty()),
                "subscribe response missing extranonce1: {subscribe_resp}"
            );

            // 3) mining.authorize — completes the handshake.
            let authorize = serde_json::json!({
                "id": 3,
                "method": "mining.authorize",
                "params": [username, "x"]
            });
            write_half
                .write_all(format!("{authorize}\n").as_bytes())
                .await?;
            let authorize_resp = read_response_for_id(&mut reader, 3, "mining.authorize").await?;
            info!("Got mining.authorize response: {authorize_resp}");
            anyhow::ensure!(
                authorize_resp.get("result").and_then(|r| r.as_bool()) == Some(true),
                "mining.authorize was not accepted: {authorize_resp}"
            );

            anyhow::Ok(())
        };

        let result = run.await;
        env.stop().await.ok();
        result?;

        info!("BIP310 SV1 handshake (configure -> subscribe -> authorize) completed");
        anyhow::Ok(())
    })
    .await
    .map_err(|_| anyhow::anyhow!("Test timed out after {}s", TEST_TIMEOUT.as_secs()))?
}
