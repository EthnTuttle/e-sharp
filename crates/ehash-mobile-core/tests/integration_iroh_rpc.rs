//! Integration tests for the mobile companion's Iroh RPC connections.
//!
//! Exercises the exact wire protocols used by the Translator (raw-bytes)
//! and Mint (JSON-newline) over loopback Iroh QUIC bidi streams.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;

use iroh::endpoint::presets;
use iroh::{EndpointAddr, EndpointId, Endpoint, RelayMode, SecretKey};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::time::timeout;

const ALPN: &[u8] = b"/ehash/rpc/1";
const TEST_TIMEOUT: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------------------
// Helpers: build loopback Iroh endpoints
// ---------------------------------------------------------------------------

async fn build_server_endpoint() -> (Endpoint, EndpointId, SocketAddr) {
    let secret = SecretKey::generate();
    let node_id = secret.public();
    let ep = Endpoint::builder(presets::Minimal)
        .secret_key(secret)
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(RelayMode::Disabled)
        .bind_addr(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
        .expect("bind addr v4")
        .bind()
        .await
        .expect("bind server endpoint");

    let addr = poll_bound_socket(&ep).await;
    (ep, node_id, addr)
}

async fn build_client_endpoint() -> Endpoint {
    let secret = SecretKey::generate();
    Endpoint::builder(presets::Minimal)
        .secret_key(secret)
        .relay_mode(RelayMode::Disabled)
        .bind_addr(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
        .expect("bind addr v4")
        .bind()
        .await
        .expect("bind client endpoint")
}

async fn poll_bound_socket(ep: &Endpoint) -> SocketAddr {
    loop {
        let bound = ep.bound_sockets();
        if let Some(addr) = bound.iter().find(|s| s.is_ipv4()).copied() {
            return addr;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

// ---------------------------------------------------------------------------
// Mock Mint server (JSON-newline protocol)
// ---------------------------------------------------------------------------

async fn run_mock_mint(ep: Endpoint) {
    while let Some(incoming) = ep.accept().await {
        let conn = match incoming.accept() {
            Ok(c) => match c.await {
                Ok(c) => c,
                Err(_) => continue,
            },
            Err(_) => continue,
        };

        tokio::spawn(async move {
            while let Ok((mut send, recv)) = conn.accept_bi().await {
                let mut reader = BufReader::new(recv);
                let mut line = String::new();
                if reader.read_line(&mut line).await.is_err() || line.is_empty() {
                    continue;
                }

                let request: Value = match serde_json::from_str(line.trim()) {
                    Ok(v) => v,
                    Err(_) => continue,
                };

                let method = request.get("method").and_then(|m| m.as_str()).unwrap_or("");

                let response = match method {
                    "get_balance" => json!({
                        "result": {
                            "total_ehash": 1000,
                            "tranches": [],
                            "estimated_sats": 200
                        }
                    }),
                    "health_check" => json!({
                        "result": {
                            "service": "ehash-mint",
                            "healthy": true,
                            "uptime_secs": 3600,
                            "version": "0.1.0-test"
                        }
                    }),
                    "get_keyset_states" => json!({
                        "result": [{
                            "keyset_id": "ks-001",
                            "state": "Active",
                            "active_since": 800000
                        }]
                    }),
                    _ => json!({
                        "error": format!("unknown method: {}", method)
                    }),
                };

                let mut bytes = serde_json::to_vec(&response).unwrap();
                bytes.push(b'\n');
                let _ = send.write_all(&bytes).await;
                let _ = send.finish();
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Mock Translator server (raw-bytes protocol)
// ---------------------------------------------------------------------------

async fn run_mock_translator(ep: Endpoint) {
    while let Some(incoming) = ep.accept().await {
        let conn = match incoming.accept() {
            Ok(c) => match c.await {
                Ok(c) => c,
                Err(_) => continue,
            },
            Err(_) => continue,
        };

        tokio::spawn(async move {
            while let Ok((mut send, mut recv)) = conn.accept_bi().await {
                let request = match recv.read_to_end(1024).await {
                    Ok(data) => data,
                    Err(_) => continue,
                };

                let response = match request.as_slice() {
                    b"get_mining_status" => serde_json::to_vec(&json!({
                        "is_mining": true,
                        "hashrate_hps": 420.5,
                        "shares_submitted": 100,
                        "shares_accepted": 98,
                        "uptime_secs": 42,
                        "upstream": "stratum+tcp://pool.example.com:3333",
                        "mode": "Pool",
                        "active_channels": 2
                    })).unwrap(),
                    b"get_config" => serde_json::to_vec(&json!({
                        "pool_url": "stratum+tcp://pool.example.com:3333",
                        "miner_count": 1
                    })).unwrap(),
                    _ => serde_json::to_vec(&json!({
                        "error": "unknown command"
                    })).unwrap(),
                };

                let _ = send.write_all(&response).await;
                let _ = send.finish();
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Client helpers — replicate the wire protocol of MintConnection/DaemonConnection
// ---------------------------------------------------------------------------

async fn mint_rpc_call(
    client: &Endpoint,
    server_addr: EndpointAddr,
    method: &str,
    params: Value,
) -> Value {
    let conn = client
        .connect(server_addr, ALPN)
        .await
        .expect("connect to mock mint");

    let (mut send, recv) = conn.open_bi().await.expect("open bidi stream");

    let request = json!({ "method": method, "params": params });
    let mut bytes = serde_json::to_vec(&request).unwrap();
    bytes.push(b'\n');

    send.write_all(&bytes).await.expect("write request");
    send.finish().expect("finish send");

    let mut reader = BufReader::new(recv);
    let mut line = String::new();
    reader.read_line(&mut line).await.expect("read response");
    serde_json::from_str(line.trim()).expect("parse response JSON")
}

async fn translator_rpc_call(
    client: &Endpoint,
    server_addr: EndpointAddr,
    command: &[u8],
) -> Vec<u8> {
    let conn = client
        .connect(server_addr, ALPN)
        .await
        .expect("connect to mock translator");

    let (mut send, mut recv) = conn.open_bi().await.expect("open bidi stream");

    send.write_all(command).await.expect("write command");
    send.finish().expect("finish send");

    recv.read_to_end(64 * 1024).await.expect("read response")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_mint_get_balance() {
    let (server_ep, server_id, server_socket) = build_server_endpoint().await;
    let server_addr = EndpointAddr::new(server_id).with_ip_addr(server_socket);

    let _server = tokio::spawn(run_mock_mint(server_ep));
    let client = build_client_endpoint().await;

    let response = timeout(
        TEST_TIMEOUT,
        mint_rpc_call(&client, server_addr, "get_balance", json!({})),
    )
    .await
    .expect("timed out");

    let result = response.get("result").expect("missing result field");
    assert_eq!(result["total_ehash"], 1000);
    assert_eq!(result["estimated_sats"], 200);
    assert_eq!(result["tranches"], json!([]));
}

#[tokio::test]
async fn test_mint_health_check() {
    let (server_ep, server_id, server_socket) = build_server_endpoint().await;
    let server_addr = EndpointAddr::new(server_id).with_ip_addr(server_socket);

    let _server = tokio::spawn(run_mock_mint(server_ep));
    let client = build_client_endpoint().await;

    let response = timeout(
        TEST_TIMEOUT,
        mint_rpc_call(&client, server_addr, "health_check", json!({})),
    )
    .await
    .expect("timed out");

    let result = response.get("result").expect("missing result field");
    assert_eq!(result["service"], "ehash-mint");
    assert_eq!(result["healthy"], true);
    assert_eq!(result["uptime_secs"], 3600);
    assert_eq!(result["version"], "0.1.0-test");
}

#[tokio::test]
async fn test_mint_get_keyset_states() {
    let (server_ep, server_id, server_socket) = build_server_endpoint().await;
    let server_addr = EndpointAddr::new(server_id).with_ip_addr(server_socket);

    let _server = tokio::spawn(run_mock_mint(server_ep));
    let client = build_client_endpoint().await;

    let response = timeout(
        TEST_TIMEOUT,
        mint_rpc_call(&client, server_addr, "get_keyset_states", json!({})),
    )
    .await
    .expect("timed out");

    let result = response.get("result").expect("missing result field");
    let states = result.as_array().expect("result should be an array");
    assert_eq!(states.len(), 1);
    assert_eq!(states[0]["keyset_id"], "ks-001");
    assert_eq!(states[0]["state"], "Active");
}

#[tokio::test]
async fn test_mint_unknown_method_returns_error() {
    let (server_ep, server_id, server_socket) = build_server_endpoint().await;
    let server_addr = EndpointAddr::new(server_id).with_ip_addr(server_socket);

    let _server = tokio::spawn(run_mock_mint(server_ep));
    let client = build_client_endpoint().await;

    let response = timeout(
        TEST_TIMEOUT,
        mint_rpc_call(&client, server_addr, "bogus_method", json!({})),
    )
    .await
    .expect("timed out");

    let err = response.get("error").expect("expected error field");
    assert!(
        err.as_str().unwrap().contains("unknown method"),
        "error should mention unknown method, got: {}",
        err
    );
}

#[tokio::test]
async fn test_translator_get_mining_status() {
    let (server_ep, server_id, server_socket) = build_server_endpoint().await;
    let server_addr = EndpointAddr::new(server_id).with_ip_addr(server_socket);

    let _server = tokio::spawn(run_mock_translator(server_ep));
    let client = build_client_endpoint().await;

    let response_bytes = timeout(
        TEST_TIMEOUT,
        translator_rpc_call(&client, server_addr, b"get_mining_status"),
    )
    .await
    .expect("timed out");

    let status: Value = serde_json::from_slice(&response_bytes).expect("parse status JSON");
    assert_eq!(status["is_mining"], true);
    assert_eq!(status["hashrate_hps"], 420.5);
    assert_eq!(status["shares_submitted"], 100);
    assert_eq!(status["shares_accepted"], 98);
    assert_eq!(status["uptime_secs"], 42);
    assert_eq!(status["upstream"], "stratum+tcp://pool.example.com:3333");
    assert_eq!(status["mode"], "Pool");
    assert_eq!(status["active_channels"], 2);
}

#[tokio::test]
async fn test_translator_get_config() {
    let (server_ep, server_id, server_socket) = build_server_endpoint().await;
    let server_addr = EndpointAddr::new(server_id).with_ip_addr(server_socket);

    let _server = tokio::spawn(run_mock_translator(server_ep));
    let client = build_client_endpoint().await;

    let response_bytes = timeout(
        TEST_TIMEOUT,
        translator_rpc_call(&client, server_addr, b"get_config"),
    )
    .await
    .expect("timed out");

    let config: Value = serde_json::from_slice(&response_bytes).expect("parse config JSON");
    assert_eq!(config["pool_url"], "stratum+tcp://pool.example.com:3333");
    assert_eq!(config["miner_count"], 1);
}

#[tokio::test]
async fn test_translator_unknown_command() {
    let (server_ep, server_id, server_socket) = build_server_endpoint().await;
    let server_addr = EndpointAddr::new(server_id).with_ip_addr(server_socket);

    let _server = tokio::spawn(run_mock_translator(server_ep));
    let client = build_client_endpoint().await;

    let response_bytes = timeout(
        TEST_TIMEOUT,
        translator_rpc_call(&client, server_addr, b"unknown_cmd"),
    )
    .await
    .expect("timed out");

    let response: Value = serde_json::from_slice(&response_bytes).expect("parse error JSON");
    assert_eq!(response["error"], "unknown command");
}

#[tokio::test]
async fn test_connection_to_invalid_node_fails() {
    let client = build_client_endpoint().await;

    let fake_id: EndpointId = SecretKey::generate().public();
    let fake_addr = EndpointAddr::new(fake_id)
        .with_ip_addr(SocketAddr::from((Ipv4Addr::LOCALHOST, 1)));

    let result = timeout(Duration::from_secs(2), client.connect(fake_addr, ALPN)).await;

    match result {
        Ok(Ok(_)) => panic!("expected connection to fail"),
        Ok(Err(_)) => {} // connection error — expected
        Err(_) => {}     // timeout — also acceptable (no server listening)
    }
}

#[tokio::test]
async fn test_mint_multiple_sequential_calls() {
    let (server_ep, server_id, server_socket) = build_server_endpoint().await;
    let server_addr = EndpointAddr::new(server_id).with_ip_addr(server_socket);

    let _server = tokio::spawn(run_mock_mint(server_ep));
    let client = build_client_endpoint().await;

    let r1 = timeout(
        TEST_TIMEOUT,
        mint_rpc_call(&client, server_addr.clone(), "get_balance", json!({})),
    )
    .await
    .expect("timed out on call 1");

    let r2 = timeout(
        TEST_TIMEOUT,
        mint_rpc_call(&client, server_addr.clone(), "health_check", json!({})),
    )
    .await
    .expect("timed out on call 2");

    let r3 = timeout(
        TEST_TIMEOUT,
        mint_rpc_call(&client, server_addr, "get_keyset_states", json!({})),
    )
    .await
    .expect("timed out on call 3");

    assert_eq!(r1["result"]["total_ehash"], 1000);
    assert_eq!(r2["result"]["healthy"], true);
    assert!(r3["result"].as_array().unwrap().len() == 1);
}

#[tokio::test]
async fn test_deserialized_mining_status_matches_mobile_type() {
    let (server_ep, server_id, server_socket) = build_server_endpoint().await;
    let server_addr = EndpointAddr::new(server_id).with_ip_addr(server_socket);

    let _server = tokio::spawn(run_mock_translator(server_ep));
    let client = build_client_endpoint().await;

    let response_bytes = timeout(
        TEST_TIMEOUT,
        translator_rpc_call(&client, server_addr, b"get_mining_status"),
    )
    .await
    .expect("timed out");

    // Deserialize into the exact type DaemonConnection uses
    let iroh_status: ehash_iroh::MiningStatus =
        serde_json::from_slice(&response_bytes).expect("deserialize as ehash_iroh::MiningStatus");

    assert!(iroh_status.is_mining);
    assert_eq!(iroh_status.hashrate_hps, 420.5);
    assert_eq!(iroh_status.shares_submitted, 100);
    assert_eq!(iroh_status.uptime_secs, 42);
    assert_eq!(iroh_status.mode, ehash_iroh::MiningMode::Pool);
}

#[tokio::test]
async fn test_deserialized_balance_matches_mobile_type() {
    let (server_ep, server_id, server_socket) = build_server_endpoint().await;
    let server_addr = EndpointAddr::new(server_id).with_ip_addr(server_socket);

    let _server = tokio::spawn(run_mock_mint(server_ep));
    let client = build_client_endpoint().await;

    let response = timeout(
        TEST_TIMEOUT,
        mint_rpc_call(&client, server_addr, "get_balance", json!({})),
    )
    .await
    .expect("timed out");

    let result = response.get("result").cloned().unwrap_or(response.clone());

    // Deserialize into the exact type MintConnection uses
    let balance: ehash_iroh::TokenBalance =
        serde_json::from_value(result).expect("deserialize as ehash_iroh::TokenBalance");

    assert_eq!(balance.total_ehash, 1000);
    assert_eq!(balance.estimated_sats, 200);
    assert!(balance.tranches.is_empty());
}
