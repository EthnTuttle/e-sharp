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
use tracing::debug;

use crate::channels::Event;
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

/// Main poller task. Spawned alongside the supervisor; runs until the process exits.
pub async fn metrics_poller_task(
    config: PollerConfig,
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

        let mut metrics_map: StructuredMetricsMap = HashMap::new();

        // Poll all services concurrently.
        let (bitcoind_result, translator_result, jdc_result, mint_result) = tokio::join!(
            poll_bitcoind(&client, &config),
            poll_sv2_monitoring(&client, config.translator_monitoring_port),
            poll_sv2_monitoring(&client, config.jdc_monitoring_port),
            poll_mint(&client, &config),
        );

        if let Some(m) = bitcoind_result {
            metrics_map.insert(ServiceId::Bitcoind, m);
        }
        if let Some(m) = translator_result {
            metrics_map.insert(ServiceId::Translator, m);
        }
        if let Some(mut m) = jdc_result {
            if m.authority_pubkey.is_none() {
                m.authority_pubkey = config.jdc_authority_pubkey.clone();
            }
            metrics_map.insert(ServiceId::Jdc, m);
        }
        if let Some(m) = mint_result {
            metrics_map.insert(ServiceId::EhashMint, m);
        }

        if !metrics_map.is_empty() {
            let _ = event_tx.send(Event::StructuredMetrics(metrics_map));
            ctx.request_repaint();
        }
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

async fn poll_bitcoind(client: &reqwest::Client, config: &PollerConfig) -> Option<ServiceMetrics> {
    let url = config.bitcoind_rpc_url.as_deref()?;

    // Build auth header from cookie file
    let auth = if let Some(cookie_path) = &config.bitcoind_cookie_path {
        match std::fs::read_to_string(cookie_path) {
            Ok(cookie) => {
                let cookie = cookie.trim();
                if let Some((user, pass)) = cookie.split_once(':') {
                    Some((user.to_string(), pass.to_string()))
                } else {
                    None
                }
            }
            Err(_) => None,
        }
    } else {
        None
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

/// Response from GET /api/v1/global
#[derive(Deserialize, Default)]
struct Sv2GlobalResponse {
    #[serde(default)]
    server: Option<Sv2ServerSummary>,
    #[serde(default, alias = "sv2_clients")]
    clients: Option<Sv2ClientsSummary>,
    #[serde(default)]
    uptime_secs: Option<u64>,
}

#[derive(Deserialize, Default)]
struct Sv2ServerSummary {
    #[serde(default)]
    connected: Option<bool>,
    #[serde(default, alias = "total_hashrate")]
    hashrate_total: Option<f64>,
    #[serde(default)]
    shares_accepted_total: Option<u64>,
    #[serde(default)]
    blocks_found_total: Option<u64>,
}

#[derive(Deserialize, Default)]
struct Sv2ClientsSummary {
    #[serde(default, alias = "total_clients")]
    total: Option<u32>,
    #[serde(default, alias = "total_hashrate")]
    hashrate_total: Option<f64>,
}

async fn poll_sv2_monitoring(
    client: &reqwest::Client,
    port: u16,
) -> Option<ServiceMetrics> {
    let base = format!("http://127.0.0.1:{}", port);

    let (global_result, iroh_result) = tokio::join!(
        poll_sv2_global(client, &base),
        poll_sv2_iroh(client, &base),
    );

    let mut metrics = global_result?;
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

    let server = global.server.unwrap_or_default();
    let clients = global.clients.unwrap_or_default();

    let hashrate = server.hashrate_total.or(clients.hashrate_total);
    let connected_miners = clients.total;

    Some(ServiceMetrics {
        connected_miners,
        shares_accepted: server.shares_accepted_total,
        hashrate,
        upstream_connected: server.connected,
        blocks_found: server.blocks_found_total,
        uptime_secs: global.uptime_secs,
        ..Default::default()
    })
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

async fn poll_mint(client: &reqwest::Client, config: &PollerConfig) -> Option<ServiceMetrics> {
    let base = config.mint_url.as_deref()?;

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
