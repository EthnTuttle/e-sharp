use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;
use tracing::debug;

/// Status returned from a bitcoind getblockchaininfo RPC call.
#[derive(Debug, Clone)]
pub struct BitcoindStatus {
    pub chain: String,
    pub blocks: u64,
    pub headers: u64,
    pub initial_block_download: bool,
    pub verification_progress: f64,
}

/// Raw JSON-RPC response envelope.
#[derive(Deserialize)]
struct JsonRpcResponse {
    result: Option<BlockchainInfo>,
    error: Option<JsonRpcError>,
}

#[derive(Deserialize)]
struct JsonRpcError {
    code: i64,
    message: String,
}

/// Deserialized `getblockchaininfo` result fields we care about.
#[derive(Deserialize)]
struct BlockchainInfo {
    chain: String,
    blocks: u64,
    headers: u64,
    #[serde(rename = "initialblockdownload")]
    initial_block_download: bool,
    verificationprogress: f64,
}

/// Check bitcoind RPC connectivity and return chain status.
///
/// Supports two auth methods:
/// - Cookie file: reads the cookie from the given path
/// - No auth: for regtest or if auth is disabled
pub async fn check_bitcoind_rpc(
    url: &str,
    cookie_path: Option<&Path>,
) -> Result<BitcoindStatus> {
    let client = reqwest::Client::new();

    let mut request = client
        .post(url)
        .header("Content-Type", "application/json")
        .body(
            r#"{"jsonrpc":"1.0","id":"hashboard","method":"getblockchaininfo","params":[]}"#,
        );

    // Apply cookie-based auth if a path is provided.
    if let Some(path) = cookie_path {
        let cookie = std::fs::read_to_string(path)
            .with_context(|| format!("Failed to read cookie file: {}", path.display()))?;
        let cookie = cookie.trim();

        // Cookie format is "__cookie__:hex-token" — use as user:pass for Basic auth.
        let (user, pass) = cookie
            .split_once(':')
            .context("Cookie file has unexpected format (missing ':')")?;

        debug!("Using cookie auth from {}", path.display());
        request = request.basic_auth(user, Some(pass));
    }

    let response = request
        .send()
        .await
        .context("Failed to connect to bitcoind RPC")?;

    let status_code = response.status();
    if status_code == reqwest::StatusCode::UNAUTHORIZED {
        anyhow::bail!("bitcoind RPC returned 401 Unauthorized — check cookie/credentials");
    }

    let body: JsonRpcResponse = response
        .json()
        .await
        .context("Failed to parse bitcoind RPC response")?;

    if let Some(err) = body.error {
        anyhow::bail!(
            "bitcoind RPC error (code {}): {}",
            err.code,
            err.message
        );
    }

    let info = body
        .result
        .context("bitcoind RPC response missing 'result' field")?;

    Ok(BitcoindStatus {
        chain: info.chain,
        blocks: info.blocks,
        headers: info.headers,
        initial_block_download: info.initial_block_download,
        verification_progress: info.verificationprogress,
    })
}

/// Try to find the bitcoind cookie file.
///
/// Strategy:
/// 1. Parse `-datadir=` from a running bitcoind systemd unit (user or system)
/// 2. Fall back to standard `~/.bitcoin/` locations based on chain
pub async fn detect_cookie_path(chain: Option<&str>) -> Option<PathBuf> {
    // Try systemd unit first (user, then system)
    if let Some(path) = cookie_from_systemd_unit("bitcoind.service").await {
        return Some(path);
    }

    // Fall back to standard locations
    let home = std::env::var("HOME").ok().map(PathBuf::from)?;
    let bitcoin_dir = home.join(".bitcoin");

    let cookie = match chain {
        None | Some("main") => bitcoin_dir.join(".cookie"),
        Some("test") => bitcoin_dir.join("testnet3").join(".cookie"),
        Some("signet") => bitcoin_dir.join("signet").join(".cookie"),
        Some("regtest") => bitcoin_dir.join("regtest").join(".cookie"),
        Some(other) => bitcoin_dir.join(other).join(".cookie"),
    };

    if cookie.exists() {
        debug!("Detected cookie file at {}", cookie.display());
        Some(cookie)
    } else {
        debug!("No cookie file found at {}", cookie.display());
        None
    }
}

/// Extract the cookie path from a running bitcoind systemd unit by parsing its
/// `-datadir=` argument, then searching for `.cookie` in that directory tree.
async fn cookie_from_systemd_unit(unit: &str) -> Option<PathBuf> {
    // Try --user first, then system
    for args in [
        vec!["--user", "show", "--property=ExecStart", unit],
        vec!["show", "--property=ExecStart", unit],
    ] {
        let output = tokio::process::Command::new("systemctl")
            .args(&args)
            .output()
            .await
            .ok()?;

        if !output.status.success() {
            continue;
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Some(datadir) = parse_datadir_from_exec_start(&stdout) {
            // Look for .cookie directly in datadir, then in chain subdirs
            let direct = PathBuf::from(&datadir).join(".cookie");
            if direct.exists() {
                debug!("Found cookie via systemd unit at {}", direct.display());
                return Some(direct);
            }
            for subdir in &["", "signet", "testnet3", "regtest"] {
                let path = if subdir.is_empty() {
                    PathBuf::from(&datadir).join(".cookie")
                } else {
                    PathBuf::from(&datadir).join(subdir).join(".cookie")
                };
                if path.exists() {
                    debug!("Found cookie via systemd unit at {}", path.display());
                    return Some(path);
                }
            }
        }
    }
    None
}

fn parse_datadir_from_exec_start(exec_start_line: &str) -> Option<String> {
    // ExecStart property format contains argv with flags like -datadir=/path
    for segment in exec_start_line.split_whitespace() {
        if let Some(dir) = segment.strip_prefix("-datadir=") {
            return Some(dir.trim_end_matches(';').to_string());
        }
    }
    None
}
