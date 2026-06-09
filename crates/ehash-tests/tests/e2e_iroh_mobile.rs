//! E2E tests: Mobile DaemonConnection over Iroh P2P
//!
//! Validates that the mobile client's `DaemonConnection` can:
//! - Connect to a real IrohEndpoint (server) via QUIC/Iroh
//! - Fail gracefully when connecting to an invalid/unreachable node
//! - Reject RPC operations when not connected
//! - Disconnect cleanly
//!
//! NOTE: The server endpoint does not run an RPC handler, so actual RPC calls
//! (get_mining_status, get_tokens, melt) will fail at the stream/connection
//! level. This is expected for E2E connectivity tests.

use std::time::Duration;

use ehash_iroh::{IrohConfig, IrohEndpoint};
use ehash_mobile_core::{DaemonConnection, MeltRequest};
use tokio::time::timeout;

/// Timeout for tests that involve real network I/O.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// Short timeout for operations expected to fail quickly.
const FAIL_TIMEOUT: Duration = Duration::from_secs(10);

/// Create a server-side IrohEndpoint in a temp directory.
async fn spawn_server_endpoint() -> (IrohEndpoint, tempfile::TempDir) {
    let tmp = tempfile::tempdir().expect("failed to create tempdir");
    let config = IrohConfig::default();
    let endpoint = IrohEndpoint::bind(tmp.path(), &config)
        .await
        .expect("failed to bind IrohEndpoint");
    (endpoint, tmp)
}

/// Test that a mobile client can connect to a running IrohEndpoint.
///
/// The server endpoint is bound and its node_id is used to create a
/// DaemonConnection. After connect() succeeds, is_connected() must be true.
#[tokio::test]
async fn test_mobile_connect() {
    let (server, _tmp) = spawn_server_endpoint().await;
    let node_id = server.node_id().to_string();

    // Spawn a minimal accept loop so the endpoint stays alive and discoverable.
    let endpoint = server.inner().clone();
    let _accept_task = tokio::spawn(async move {
        // Accept incoming connections in a loop (will never respond, but keeps endpoint alive).
        while let Some(incoming) = endpoint.accept().await {
            // Accept the connection but do nothing with it.
            let _conn = incoming.accept();
        }
    });

    let mut conn = DaemonConnection::new(node_id);
    assert!(!conn.is_connected(), "should not be connected before connect()");

    let result = timeout(CONNECT_TIMEOUT, conn.connect()).await;
    let result = result.expect("connect() timed out");
    result.expect("connect() should succeed when endpoint is reachable");

    assert!(conn.is_connected(), "should be connected after connect()");
}

/// Test that connecting with an invalid/random node_id fails.
///
/// A garbage string that cannot be parsed as an EndpointId should cause
/// connect() to return an Error::Connection.
#[tokio::test]
async fn test_mobile_connect_invalid() {
    let garbage_node_id = "not-a-valid-node-id-at-all-garbage-1234".to_string();
    let mut conn = DaemonConnection::new(garbage_node_id);

    let result = timeout(FAIL_TIMEOUT, conn.connect()).await;
    let result = result.expect("connect() timed out unexpectedly");

    assert!(result.is_err(), "connect() should fail with invalid node_id");
    assert!(!conn.is_connected(), "should not be connected after failed connect()");

    // Verify it is a Connection error variant.
    let err = result.unwrap_err();
    match err {
        ehash_mobile_core::Error::Connection(_) => {} // expected
        other => panic!("Expected Error::Connection, got: {:?}", other),
    }
}

/// Test that RPC operations fail with Error::Connection when not connected.
///
/// Before calling connect(), all operations that require a connection should
/// immediately return Error::Connection.
#[tokio::test]
async fn test_mobile_operations_require_connection() {
    let fake_node_id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string();
    let conn = DaemonConnection::new(fake_node_id);

    assert!(!conn.is_connected());

    // get_mining_status should fail
    let result = conn.get_mining_status().await;
    assert!(result.is_err());
    match result.unwrap_err() {
        ehash_mobile_core::Error::Connection(msg) => {
            assert!(msg.contains("Not connected"), "unexpected message: {msg}");
        }
        other => panic!("Expected Error::Connection for get_mining_status, got: {:?}", other),
    }

    // get_tokens should fail
    let result = conn.get_tokens().await;
    assert!(result.is_err());
    match result.unwrap_err() {
        ehash_mobile_core::Error::Connection(msg) => {
            assert!(msg.contains("Not connected"), "unexpected message: {msg}");
        }
        other => panic!("Expected Error::Connection for get_tokens, got: {:?}", other),
    }

    // melt should fail
    let melt_req = MeltRequest {
        ehash_amount: 1000,
        keyset_id: None,
        bolt11: None,
    };
    let result = conn.melt(melt_req).await;
    assert!(result.is_err());
    match result.unwrap_err() {
        ehash_mobile_core::Error::Connection(msg) => {
            assert!(msg.contains("Not connected"), "unexpected message: {msg}");
        }
        other => panic!("Expected Error::Connection for melt, got: {:?}", other),
    }
}

/// Test that disconnect() transitions state correctly.
///
/// After a successful connect(), calling disconnect() should:
/// - Set is_connected() to false
/// - Drop the internal IrohClient
#[tokio::test]
async fn test_mobile_disconnect() {
    let (server, _tmp) = spawn_server_endpoint().await;
    let node_id = server.node_id().to_string();

    // Spawn accept loop to keep endpoint alive.
    let endpoint = server.inner().clone();
    let _accept_task = tokio::spawn(async move {
        while let Some(incoming) = endpoint.accept().await {
            let _conn = incoming.accept();
        }
    });

    let mut conn = DaemonConnection::new(node_id);

    // Connect first.
    let result = timeout(CONNECT_TIMEOUT, conn.connect()).await;
    let result = result.expect("connect() timed out");
    result.expect("connect() should succeed");
    assert!(conn.is_connected());

    // Disconnect.
    conn.disconnect();
    assert!(!conn.is_connected(), "should not be connected after disconnect()");

    // Operations should fail after disconnect.
    let result = conn.get_mining_status().await;
    assert!(result.is_err(), "operations should fail after disconnect");
    match result.unwrap_err() {
        ehash_mobile_core::Error::Connection(_) => {} // expected
        other => panic!("Expected Error::Connection after disconnect, got: {:?}", other),
    }
}
