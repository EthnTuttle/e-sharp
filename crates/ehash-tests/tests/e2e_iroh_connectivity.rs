//! E2E tests for core Iroh transport connectivity.
//!
//! Tests IrohEndpoint binding, IrohClient connections, and identity persistence
//! without any business logic or external binaries.

use std::time::Duration;

use anyhow::Result;
use tokio::time::timeout;

use ehash_iroh::admission::AdmissionMode;
use ehash_iroh::{EndpointId, IrohClient, IrohConfig, IrohEndpoint};

/// Helper: spawn a background accept loop that accepts incoming connections
/// on the endpoint and holds them open (does not process streams).
fn spawn_accept_loop(endpoint: &IrohEndpoint) {
    let inner = endpoint.inner().clone();
    tokio::spawn(async move {
        loop {
            match inner.accept().await {
                Some(incoming) => {
                    // Accept the connection in a subtask so we can continue accepting
                    tokio::spawn(async move {
                        match incoming.await {
                            Ok(conn) => {
                                // Hold connection open until the other side closes it
                                // Accept any bi streams so the open_bi on the client side unblocks
                                loop {
                                    match conn.accept_bi().await {
                                        Ok((mut send, mut recv)) => {
                                            // Echo loop: read and echo back
                                            tokio::spawn(async move {
                                                let mut buf = vec![0u8; 4096];
                                                loop {
                                                    match recv.read(&mut buf).await {
                                                        Ok(Some(n)) => {
                                                            if send.write_all(&buf[..n]).await.is_err() {
                                                                break;
                                                            }
                                                        }
                                                        _ => break,
                                                    }
                                                }
                                            });
                                        }
                                        Err(_) => break,
                                    }
                                }
                            }
                            Err(_) => {}
                        }
                    });
                }
                None => break,
            }
        }
    });
}

/// Test that a client can connect to an endpoint and open a bi-directional stream.
#[tokio::test]
async fn test_client_connects_to_endpoint() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = IrohConfig::default();

    // Bind endpoint with Open admission
    let mut endpoint = IrohEndpoint::bind(dir.path(), &config).await?;
    endpoint.admission = ehash_iroh::AdmissionPolicy::new(AdmissionMode::Open, vec![]);

    // Parse the server's EndpointId
    let server_id: EndpointId = endpoint.node_id().parse()?;

    // Spawn accept loop
    spawn_accept_loop(&endpoint);

    // Create client and connect
    let client = IrohClient::new().await?;
    let conn = timeout(Duration::from_secs(10), client.connect(server_id)).await??;

    // Open a bi-directional stream
    let (mut send, mut recv) = timeout(Duration::from_secs(5), conn.open_bi()).await??;

    // Send "hello" and read echo
    send.write_all(b"hello").await?;
    send.finish()?;

    let mut buf = vec![0u8; 16];
    let response = timeout(Duration::from_secs(5), recv.read(&mut buf)).await??;
    assert_eq!(response, Some(5));
    assert_eq!(&buf[..5], b"hello");

    Ok(())
}

/// Test that the endpoint node_id is stable across restarts (key persisted to disk).
#[tokio::test]
async fn test_endpoint_node_id_stable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = IrohConfig::default();

    // First bind
    let endpoint1 = IrohEndpoint::bind(dir.path(), &config).await?;
    let id1 = endpoint1.node_id().to_string();
    drop(endpoint1);

    // Second bind from same config directory
    let endpoint2 = IrohEndpoint::bind(dir.path(), &config).await?;
    let id2 = endpoint2.node_id().to_string();

    assert_eq!(id1, id2, "node_id should be stable across restarts");

    Ok(())
}

/// Test that multiple clients can connect to the same endpoint concurrently.
#[tokio::test]
async fn test_multiple_clients_connect() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = IrohConfig::default();

    let mut endpoint = IrohEndpoint::bind(dir.path(), &config).await?;
    endpoint.admission = ehash_iroh::AdmissionPolicy::new(AdmissionMode::Open, vec![]);

    let server_id: EndpointId = endpoint.node_id().parse()?;
    spawn_accept_loop(&endpoint);

    // Create 3 independent clients and connect them all
    let mut connections = Vec::new();
    for _ in 0..3 {
        let client = IrohClient::new().await?;
        let conn = timeout(Duration::from_secs(10), client.connect(server_id)).await??;
        connections.push((client, conn));
    }

    assert_eq!(connections.len(), 3);

    // Verify each connection is usable by opening a bi stream
    for (_client, conn) in &connections {
        let (_send, _recv) = timeout(Duration::from_secs(5), conn.open_bi()).await??;
    }

    Ok(())
}

/// Test that connecting to a nonexistent/random EndpointId fails.
#[tokio::test]
async fn test_client_connect_invalid_id() -> Result<()> {
    let client = IrohClient::new().await?;

    // Generate a random EndpointId that nobody is listening on.
    // We bind a temporary endpoint just to get a valid-format ID, then drop it.
    let tmp_dir = tempfile::tempdir()?;
    let config = IrohConfig::default();
    let tmp_endpoint = IrohEndpoint::bind(tmp_dir.path(), &config).await?;
    let phantom_id: EndpointId = tmp_endpoint.node_id().parse()?;
    drop(tmp_endpoint);

    // Attempt to connect with a short timeout - should fail
    let result = timeout(Duration::from_secs(3), client.connect(phantom_id)).await;

    match result {
        Err(_) => {
            // Timeout elapsed - expected, nobody is accepting
        }
        Ok(Err(_)) => {
            // Connection error - also acceptable
        }
        Ok(Ok(_)) => {
            panic!("Expected connection to fail for a dropped endpoint");
        }
    }

    Ok(())
}
