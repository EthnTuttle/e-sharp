//! Structured metrics poller — polls service APIs on a timer and emits structured metrics.
//!
//! Replaces fragile log-line parsing for services that expose HTTP/RPC APIs:
//! - **bitcoind**: JSON-RPC (getblockchaininfo + getnetworkinfo)
//! - **SV2 roles (JDC, Translator)**: monitoring HTTP endpoints (/api/v1/global, /api/v1/clients)
//! - **ehash-mint**: already polled by the wallet task; we only add a lightweight /v1/info check
//!
//! The poller runs as a sibling tokio task alongside the supervisor. It sends
//! `Event::StructuredMetrics` through the standard event channel every poll interval.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui;
use serde::Deserialize;
use tokio::sync::watch;
use tracing::debug;

use crate::channels::Event;
use crate::supervisor::endpoints::{BitcoindTarget, CookieSource, Endpoints};
use crate::types::ServiceId;

/// Poll interval for structured metrics.
const POLL_INTERVAL: Duration = Duration::from_secs(7);

/// HTTP request timeout per service.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Structured metrics for a single service, obtained from its API.
#[derive(Debug, Clone, Default)]
pub struct ServiceMetrics {
    /// Bitcoin block height (bitcoind or sv2 roles that report it).
    pub block_height: Option<u64>,
    /// Number of headers known (bitcoind).
    pub headers: Option<u64>,
    /// Bitcoin chain name (main/test/signet/regtest).
    pub chain: Option<String>,
    /// Whether bitcoind is in IBD.
    pub initial_block_download: Option<bool>,
    /// Sync progress 0.0..1.0.
    pub verification_progress: Option<f64>,
    /// Peer/connection count.
    pub peers: Option<u32>,
    /// Number of connected downstream miners (SV2 roles).
    pub connected_miners: Option<u32>,
    /// Total accepted shares (SV2 roles).
    pub shares_accepted: Option<u64>,
    /// Total hashrate reported by the monitoring endpoint.
    pub hashrate: Option<f64>,
    /// Whether upstream (pool) connection is healthy.
    pub upstream_connected: Option<bool>,
    /// Blocks found (SV2 roles).
    pub blocks_found: Option<u64>,
    /// Service uptime in seconds (SV2 monitoring).
    pub uptime_secs: Option<u64>,
    /// Mint active keysets count.
    pub active_keysets: Option<u32>,
    /// Iroh node ID (from /v1/iroh/info).
    pub iroh_node_id: Option<String>,
    /// SV2 authority public key (from JDC config).
    pub authority_pubkey: Option<String>,
}

/// Container for all polled structured metrics.
pub type StructuredMetricsMap = HashMap<ServiceId, ServiceMetrics>;

// ---------------------------------------------------------------------------
// Poller configuration
// ---------------------------------------------------------------------------

/// Configuration needed by the poller to reach each service's API.
#[derive(Debug, Clone)]
pub struct PollerConfig {
    /// bitcoind JSON-RPC URL, e.g. "http://127.0.0.1:8332"
    pub bitcoind_rpc_url: Option<String>,
    /// Path to bitcoind cookie file for auth.
    pub bitcoind_cookie_path: Option<PathBuf>,
    /// SV2 Translator monitoring port (HTTP).
    pub translator_monitoring_port: u16,
    /// SV2 JDC monitoring port (HTTP).
    pub jdc_monitoring_port: u16,
    /// ehash-mint HTTP base URL.
    pub mint_url: Option<String>,
    /// SV2 authority public key read from JDC config.
    pub jdc_authority_pubkey: Option<String>,
}

impl Default for PollerConfig {
    fn default() -> Self {
        Self {
            bitcoind_rpc_url: None,
            bitcoind_cookie_path: None,
            translator_monitoring_port: 8080,
            jdc_monitoring_port: 8081,
            mint_url: None,
            jdc_authority_pubkey: None,
        }
    }
}

impl PollerConfig {
    /// Build poller config from the app's environment.
    ///
    /// Reads the .env file (if configured) to find BITCOIND_RPC_URL and cookie path,
    /// reads the JDC config for monitoring_address, and reads the mint config for
    /// its listen port. Falls back to hardcoded defaults if configs aren't found.
    pub fn from_env(env_file: Option<&Path>, mint_url: Option<&str>) -> Self {
        let mut cfg = Self::default();

        cfg.mint_url = mint_url.map(|s| s.to_string());

        // Try to read bitcoind config from env file
        if let Some(env_path) = env_file {
            if let Ok(contents) = std::fs::read_to_string(env_path) {
                for line in contents.lines() {
                    let line = line.trim();
                    if line.starts_with('#') || line.is_empty() {
                        continue;
                    }
                    if let Some((key, value)) = line.split_once('=') {
                        let key = key.trim();
                        let value = value.trim().trim_matches('"').trim_matches('\'');
                        match key {
                            "BITCOIND_RPC_URL" | "BITCOIN_RPC_URL" => {
                                cfg.bitcoind_rpc_url = Some(value.to_string());
                            }
                            "BITCOIND_COOKIE_PATH" | "BITCOIN_COOKIE_PATH" => {
                                cfg.bitcoind_cookie_path = Some(PathBuf::from(value));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        // Fallback: if no RPC URL found, try the standard bitcoind default
        if cfg.bitcoind_rpc_url.is_none() {
            cfg.bitcoind_rpc_url = Some("http://127.0.0.1:8332".to_string());
        }

        // Try to detect cookie path if not set
        if cfg.bitcoind_cookie_path.is_none() {
            if let Ok(home) = std::env::var("HOME") {
                let candidates = [
                    PathBuf::from(&home).join(".bitcoin/.cookie"),
                    PathBuf::from(&home).join(".bitcoin/signet/.cookie"),
                    PathBuf::from(&home).join(".bitcoin/testnet3/.cookie"),
                    PathBuf::from(&home).join(".bitcoin/regtest/.cookie"),
                ];
                for path in &candidates {
                    if path.exists() {
                        cfg.bitcoind_cookie_path = Some(path.clone());
                        break;
                    }
                }
            }
        }

        // Read JDC monitoring port and authority key from its config file
        if let Ok(home) = std::env::var("HOME") {
            let jdc_config_path = PathBuf::from(&home).join(".local/share/ehash-jdc/jdc-config.toml");
            if let Ok(contents) = std::fs::read_to_string(&jdc_config_path) {
                if let Some(port) = parse_monitoring_port(&contents) {
                    cfg.jdc_monitoring_port = port;
                }
                cfg.jdc_authority_pubkey = parse_authority_pubkey(&contents);
            }
        }

        // Derive mint URL from its config if not explicitly set
        if cfg.mint_url.is_none() {
            if let Ok(home) = std::env::var("HOME") {
                let mint_config_path = PathBuf::from(&home).join(".local/share/ehash-mint/config.toml");
                if let Ok(contents) = std::fs::read_to_string(&mint_config_path) {
                    if let Some(url) = parse_mint_listen_url(&contents) {
                        cfg.mint_url = Some(url);
                    }
                }
            }
        }

        cfg
    }
}

/// Parse `authority_public_key = "..."` from a JDC TOML config.
fn parse_authority_pubkey(toml_content: &str) -> Option<String> {
    for line in toml_content.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("authority_public_key") {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('=') {
                let val = rest.trim().trim_matches('"').trim_matches('\'');
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

/// Parse `monitoring_address = "host:port"` from a JDC TOML config.
fn parse_monitoring_port(toml_content: &str) -> Option<u16> {
    for line in toml_content.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("monitoring_address") {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('=') {
                let val = rest.trim().trim_matches('"').trim_matches('\'');
                if let Some((_host, port_str)) = val.rsplit_once(':') {
                    return port_str.parse().ok();
                }
            }
        }
    }
    None
}

/// Parse mint `[mint]` section's listen_host/listen_port into an HTTP URL.
fn parse_mint_listen_url(toml_content: &str) -> Option<String> {
    let mut in_mint_section = false;
    let mut host: Option<String> = None;
    let mut port: Option<u16> = None;

    for line in toml_content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_mint_section = trimmed == "[mint]";
            continue;
        }
        if !in_mint_section {
            continue;
        }
        if let Some((key, value)) = trimmed.split_once('=') {
            let key = key.trim();
            let value = value.trim().trim_matches('"').trim_matches('\'');
            match key {
                "listen_host" => host = Some(value.to_string()),
                "listen_port" => port = value.parse().ok(),
                _ => {}
            }
        }
    }

    match (host, port) {
        (Some(h), Some(p)) => {
            let h = if h == "0.0.0.0" { "127.0.0.1".to_string() } else { h };
            Some(format!("http://{}:{}", h, p))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Poller task
// ---------------------------------------------------------------------------

/// Main poller task. Spawned alongside the supervisor; runs until the process
/// exits. Targets are read from a `watch<Endpoints>` snapshot the supervisor
/// publishes — a `None` endpoint means "unavailable", and the poller emits a
/// cleared `ServiceMetrics` for it so the HUD blanks instead of showing stale
/// (or, worse, a local daemon's) data.
pub async fn metrics_poller_task(
    ep_rx: watch::Receiver<Endpoints>,
    event_tx: Sender<Event>,
    ctx: egui::Context,
) {
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .unwrap_or_default();

    let mut interval = tokio::time::interval(POLL_INTERVAL);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        interval.tick().await;

        let ep = ep_rx.borrow().clone();

        let mut metrics_map: StructuredMetricsMap = HashMap::new();

        // Poll all services concurrently. Each takes an Option endpoint and
        // yields None when unavailable.
        let (bitcoind_result, translator_result, jdc_result, mint_result) = tokio::join!(
            poll_bitcoind(&client, ep.bitcoind.as_ref()),
            poll_sv2_monitoring(&client, ep.translator_monitoring),
            poll_sv2_monitoring(&client, ep.jdc_monitoring),
            poll_mint(&client, ep.mint_url.as_deref()),
        );

        // For each service, insert real metrics if we got them, else a cleared
        // default so the HUD stops showing stale values.
        metrics_map.insert(ServiceId::Bitcoind, bitcoind_result.unwrap_or_default());
        metrics_map.insert(
            ServiceId::Translator,
            translator_result.unwrap_or_default(),
        );

        let mut jdc = jdc_result.unwrap_or_default();
        if jdc.authority_pubkey.is_none() {
            jdc.authority_pubkey = ep.jdc_authority_pubkey.clone();
        }
        metrics_map.insert(ServiceId::Jdc, jdc);

        metrics_map.insert(ServiceId::EhashMint, mint_result.unwrap_or_default());

        // Always emit: cleared entries must reach the UI to blank stale HUDs.
        let _ = event_tx.send(Event::StructuredMetrics(metrics_map));
        ctx.request_repaint();
    }
}

// ---------------------------------------------------------------------------
// bitcoind polling
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RpcResponse<T> {
    result: Option<T>,
    #[allow(dead_code)]
    error: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct BlockchainInfoResult {
    chain: String,
    blocks: u64,
    headers: u64,
    #[serde(rename = "initialblockdownload")]
    initial_block_download: bool,
    verificationprogress: f64,
}

#[derive(Deserialize)]
struct NetworkInfoResult {
    connections: u32,
}

async fn poll_bitcoind(
    client: &reqwest::Client,
    target: Option<&BitcoindTarget>,
) -> Option<ServiceMetrics> {
    let target = target?;
    let url = target.url.as_str();

    // Resolve auth: a local cookie file is read here; an inline cookie (e.g.
    // fetched from the remote host over SSH) is used directly. Empty ⇒ no auth.
    let auth = match &target.cookie {
        CookieSource::LocalPath(cookie_path) => match std::fs::read_to_string(cookie_path) {
            Ok(cookie) => cookie
                .trim()
                .split_once(':')
                .map(|(u, p)| (u.to_string(), p.to_string())),
            Err(_) => None,
        },
        CookieSource::Inline(cookie) => cookie
            .trim()
            .split_once(':')
            .map(|(u, p)| (u.to_string(), p.to_string())),
    };

    // getblockchaininfo
    let blockchain_info = {
        let mut req = client
            .post(url)
            .header("Content-Type", "application/json")
            .body(r#"{"jsonrpc":"1.0","id":"poller","method":"getblockchaininfo","params":[]}"#);

        if let Some((ref user, ref pass)) = auth {
            req = req.basic_auth(user, Some(pass));
        }

        match req.send().await {
            Ok(resp) => {
                let body: RpcResponse<BlockchainInfoResult> =
                    resp.json().await.unwrap_or(RpcResponse { result: None, error: None });
                body.result
            }
            Err(e) => {
                debug!("bitcoind RPC poll failed: {}", e);
                return None;
            }
        }
    };

    // getnetworkinfo
    let network_info = {
        let mut req = client
            .post(url)
            .header("Content-Type", "application/json")
            .body(r#"{"jsonrpc":"1.0","id":"poller","method":"getnetworkinfo","params":[]}"#);

        if let Some((ref user, ref pass)) = auth {
            req = req.basic_auth(user, Some(pass));
        }

        match req.send().await {
            Ok(resp) => {
                let body: RpcResponse<NetworkInfoResult> =
                    resp.json().await.unwrap_or(RpcResponse { result: None, error: None });
                body.result
            }
            Err(e) => {
                debug!("bitcoind getnetworkinfo poll failed: {}", e);
                None
            }
        }
    };

    let bc = blockchain_info?;

    Some(ServiceMetrics {
        block_height: Some(bc.blocks),
        headers: Some(bc.headers),
        chain: Some(bc.chain),
        initial_block_download: Some(bc.initial_block_download),
        verification_progress: Some(bc.verificationprogress),
        peers: network_info.map(|n| n.connections),
        ..Default::default()
    })
}

// ---------------------------------------------------------------------------
// SV2 monitoring polling (shared by JDC and Translator)
// ---------------------------------------------------------------------------

/// Response from GET /api/v1/global.
///
/// Mirrors the monitoring API's `GlobalInfo` (stratum-apps
/// `monitoring/mod.rs`): `server`/`sv2_clients`/`sv1_clients` are each
/// omitted (JSON `null`) when that monitoring source isn't enabled — Pool/JDC
/// emit `server` + `sv2_clients`; tProxy/Translator emit `server` +
/// `sv1_clients`.
#[derive(Deserialize, Default)]
struct Sv2GlobalResponse {
    #[serde(default)]
    server: Option<Sv2ServerSummary>,
    #[serde(default)]
    sv2_clients: Option<Sv2ClientsSummary>,
    #[serde(default)]
    sv1_clients: Option<Sv1ClientsSummary>,
    #[serde(default)]
    uptime_secs: Option<u64>,
}

/// Server (upstream) summary — matches monitoring `ServerSummary`.
///
/// The API exposes NO "connected" flag and NO share/block counters here; those
/// counters live per-channel at `/api/v1/server/channels` (see
/// `Sv2ServerChannelsResponse`). Upstream health is derived from `total_channels`.
#[derive(Deserialize, Default)]
struct Sv2ServerSummary {
    #[serde(default)]
    total_channels: u32,
    #[serde(default)]
    total_hashrate: f64,
}

/// Sv2 downstream clients summary — matches monitoring `Sv2ClientsSummary`.
#[derive(Deserialize, Default)]
struct Sv2ClientsSummary {
    #[serde(default)]
    total_clients: u32,
    #[serde(default)]
    total_hashrate: f64,
}

/// Sv1 downstream clients summary (tProxy/Translator) — matches monitoring
/// `Sv1ClientsSummary`.
#[derive(Deserialize, Default)]
struct Sv1ClientsSummary {
    #[serde(default)]
    total_clients: u32,
    #[serde(default)]
    total_hashrate: f64,
}

/// Response from GET /api/v1/server/channels (paginated).
///
/// The global summary has no share/block totals, so we read them from the
/// per-channel endpoint and aggregate across the upstream server channels.
/// Both `ServerExtendedChannelInfo` and `ServerStandardChannelInfo` carry
/// `shares_submitted` and `blocks_found`, so one struct deserializes both arrays.
#[derive(Deserialize, Default)]
struct Sv2ServerChannelsResponse {
    #[serde(default)]
    extended_channels: Vec<Sv2ServerChannelInfo>,
    #[serde(default)]
    standard_channels: Vec<Sv2ServerChannelInfo>,
}

#[derive(Deserialize, Default)]
struct Sv2ServerChannelInfo {
    #[serde(default)]
    shares_submitted: u64,
    #[serde(default)]
    blocks_found: u64,
}

async fn poll_sv2_monitoring(
    client: &reqwest::Client,
    port: Option<u16>,
) -> Option<ServiceMetrics> {
    let port = port?;
    let base = format!("http://127.0.0.1:{}", port);

    let (global_result, channels_result, iroh_result) = tokio::join!(
        poll_sv2_global(client, &base),
        poll_sv2_server_channels(client, &base),
        poll_sv2_iroh(client, &base),
    );

    let mut metrics = global_result?;
    if let Some((shares_submitted, blocks_found)) = channels_result {
        // The HUD labels this "Shares Submitted"; map to the (upstream)
        // shares this role has submitted to the pool/JDS.
        metrics.shares_accepted = Some(shares_submitted);
        metrics.blocks_found = Some(blocks_found);
    }
    if let Some(node_id) = iroh_result {
        metrics.iroh_node_id = Some(node_id);
    }
    Some(metrics)
}

async fn poll_sv2_global(client: &reqwest::Client, base: &str) -> Option<ServiceMetrics> {
    let url = format!("{}/api/v1/global", base);

    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            debug!("SV2 monitoring {} returned {}", base, r.status());
            return None;
        }
        Err(e) => {
            debug!("SV2 monitoring {} unreachable: {}", base, e);
            return None;
        }
    };

    let global: Sv2GlobalResponse = match resp.json().await {
        Ok(g) => g,
        Err(e) => {
            debug!("SV2 monitoring {} JSON parse error: {}", base, e);
            return None;
        }
    };

    // Hashrate: prefer the upstream server total, else downstream (sv2 or sv1).
    let hashrate = global
        .server
        .as_ref()
        .map(|s| s.total_hashrate)
        .or_else(|| global.sv2_clients.as_ref().map(|c| c.total_hashrate))
        .or_else(|| global.sv1_clients.as_ref().map(|c| c.total_hashrate));

    // Downstream miners: Sv2 clients (Pool/JDC) or Sv1 clients (tProxy/Translator).
    let connected_miners = global
        .sv2_clients
        .as_ref()
        .map(|c| c.total_clients)
        .or_else(|| global.sv1_clients.as_ref().map(|c| c.total_clients));

    // No "connected" flag exists in the API; treat "at least one channel open
    // with the upstream server" as connected. `None` (no server monitoring)
    // leaves the field to the log-scraping fallback.
    let upstream_connected = global.server.as_ref().map(|s| s.total_channels > 0);

    Some(ServiceMetrics {
        connected_miners,
        hashrate,
        upstream_connected,
        uptime_secs: global.uptime_secs,
        ..Default::default()
    })
}

/// Aggregate `(shares_submitted, blocks_found)` across all upstream server
/// channels. Returns `None` when the server endpoint is unavailable (e.g. 404
/// because server monitoring isn't enabled), leaving those HUD cells to fall
/// back to log scraping instead of showing a misleading zero.
async fn poll_sv2_server_channels(client: &reqwest::Client, base: &str) -> Option<(u64, u64)> {
    // Request the max page size so a single call covers all upstream channels
    // (an upstream connection has very few — typically one).
    let url = format!("{}/api/v1/server/channels?limit=100", base);

    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(_) | Err(_) => return None,
    };

    let body: Sv2ServerChannelsResponse = resp.json().await.ok()?;

    let mut shares_submitted = 0u64;
    let mut blocks_found = 0u64;
    for ch in body
        .extended_channels
        .iter()
        .chain(body.standard_channels.iter())
    {
        shares_submitted += ch.shares_submitted;
        blocks_found += ch.blocks_found;
    }
    Some((shares_submitted, blocks_found))
}

async fn poll_sv2_iroh(client: &reqwest::Client, base: &str) -> Option<String> {
    let url = format!("{}/api/v1/iroh", base);

    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(_) | Err(_) => return None,
    };

    let info: IrohInfoResponse = resp.json().await.ok()?;
    Some(info.node_id)
}

// ---------------------------------------------------------------------------
// ehash-mint polling (lightweight — just keyset count from /v1/keysets/lifecycle)
// ---------------------------------------------------------------------------

async fn poll_mint(client: &reqwest::Client, mint_url: Option<&str>) -> Option<ServiceMetrics> {
    let base = mint_url?;

    let (keysets_result, iroh_result) = tokio::join!(
        poll_mint_keysets(client, base),
        poll_mint_iroh_info(client, base),
    );

    let active_keysets = keysets_result;
    let iroh_node_id = iroh_result;

    if active_keysets.is_none() && iroh_node_id.is_none() {
        return None;
    }

    Some(ServiceMetrics {
        active_keysets,
        iroh_node_id,
        ..Default::default()
    })
}

async fn poll_mint_keysets(client: &reqwest::Client, base: &str) -> Option<u32> {
    let url = format!("{}/v1/keysets/lifecycle", base);

    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(_) | Err(_) => return None,
    };

    let body: serde_json::Value = resp.json().await.ok()?;
    body.as_array()
        .map(|arr| {
            arr.iter()
                .filter(|ks| {
                    ks["state"]
                        .as_str()
                        .map(|s| s.eq_ignore_ascii_case("active"))
                        .unwrap_or(false)
                })
                .count() as u32
        })
        .or_else(|| {
            body["keysets"].as_array().map(|arr| {
                arr.iter()
                    .filter(|ks| {
                        ks["state"]
                            .as_str()
                            .map(|s| s.eq_ignore_ascii_case("active"))
                            .unwrap_or(false)
                    })
                    .count() as u32
            })
        })
}

#[derive(Deserialize)]
struct IrohInfoResponse {
    node_id: String,
}

async fn poll_mint_iroh_info(client: &reqwest::Client, base: &str) -> Option<String> {
    let url = format!("{}/v1/iroh/info", base);

    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(_) | Err(_) => return None,
    };

    let info: IrohInfoResponse = resp.json().await.ok()?;
    Some(info.node_id)
}
