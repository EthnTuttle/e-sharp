//! Sync gate: polls bitcoind RPC to verify IBD is complete before starting the mint.

use anyhow::Result;
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub struct SyncStatus {
    pub synced: bool,
    pub progress: f64,
    pub blocks: u64,
    pub headers: u64,
}

/// Check if bitcoind is synced by calling getblockchaininfo.
/// Supports http:// and https:// schemes.
/// Returns Ok(SyncStatus) on successful RPC call, Err on connection failure.
pub async fn check_sync(
    scheme: &str,
    host: &str,
    port: u16,
    user: &str,
    password: &str,
) -> Result<SyncStatus> {
    let url = format!("{}://{}:{}/", scheme, host, port);
    let payload = serde_json::json!({
        "jsonrpc": "1.0",
        "method": "getblockchaininfo",
        "params": []
    });

    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(std::time::Duration::from_secs(15))
        .build()?;

    let response = client
        .post(&url)
        .basic_auth(user, Some(password))
        .json(&payload)
        .send()
        .await?;

    let body: serde_json::Value = response.json().await?;
    let result = body
        .get("result")
        .ok_or_else(|| anyhow::anyhow!("No result in RPC response"))?;

    Ok(SyncStatus {
        synced: !result["initialblockdownload"].as_bool().unwrap_or(true),
        progress: result["verificationprogress"].as_f64().unwrap_or(0.0),
        blocks: result["blocks"].as_u64().unwrap_or(0),
        headers: result["headers"].as_u64().unwrap_or(0),
    })
}

/// Wait for bitcoind to be synced, polling every interval.
/// Calls progress_fn with each poll result for UI updates.
pub async fn wait_for_sync<F>(
    scheme: &str,
    host: &str,
    port: u16,
    user: &str,
    password: &str,
    poll_interval: std::time::Duration,
    mut progress_fn: F,
) -> Result<()>
where
    F: FnMut(SyncStatus),
{
    loop {
        match check_sync(scheme, host, port, user, password).await {
            Ok(status) => {
                progress_fn(status.clone());
                if status.synced {
                    info!(blocks = status.blocks, "bitcoind sync complete");
                    return Ok(());
                }
                info!(
                    progress = format!("{:.1}%", status.progress * 100.0),
                    blocks = status.blocks,
                    headers = status.headers,
                    "Waiting for bitcoind sync..."
                );
            }
            Err(e) => {
                warn!(error = %e, "Failed to reach bitcoind RPC, retrying...");
            }
        }
        tokio::time::sleep(poll_interval).await;
    }
}
