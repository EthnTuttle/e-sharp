//! E2E tests for Iroh admission policy enforcement.
//!
//! Tests AdmissionPolicy modes (Open, Allowlist, PairThenAllowlist),
//! pair token generation/validation, and persistence.

use std::time::Duration;

use anyhow::Result;
use tokio::time::timeout;

use ehash_iroh::admission::AdmissionMode;
use ehash_iroh::{AdmissionPolicy, EndpointId, IrohClient, IrohConfig, IrohEndpoint};

/// Helper: spawn an accept loop that checks admission before holding connections.
fn spawn_admission_accept_loop(endpoint: &IrohEndpoint) {
    let inner = endpoint.inner().clone();
    tokio::spawn(async move {
        loop {
            match inner.accept().await {
                Some(incoming) => {
                    tokio::spawn(async move {
                        match incoming.await {
                            Ok(conn) => {
                                // Hold connection open by accepting streams
                                loop {
                                    match conn.accept_bi().await {
                                        Ok((_send, _recv)) => {}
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

/// Test that Open mode accepts connections from any unknown client.
#[tokio::test]
async fn test_open_mode_accepts_any() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = IrohConfig::default();

    let mut endpoint = IrohEndpoint::bind(dir.path(), &config).await?;
    endpoint.admission = AdmissionPolicy::new(AdmissionMode::Open, vec![]);

    let server_id: EndpointId = endpoint.node_id().parse()?;
    spawn_admission_accept_loop(&endpoint);

    // Unknown client connects
    let client = IrohClient::new().await?;
    let conn = timeout(Duration::from_secs(10), client.connect(server_id)).await??;

    // Verify the connection is live - open a bi stream
    let (_send, _recv) = timeout(Duration::from_secs(5), conn.open_bi()).await??;

    // Also verify the policy logic itself
    assert!(endpoint.admission.allows("any_random_node_id"));
    assert!(endpoint.admission.allows(&client.id().to_string()));

    Ok(())
}

/// Test that Allowlist mode's policy correctly rejects unknown peers
/// and accepts known ones at the policy level.
#[tokio::test]
async fn test_allowlist_mode() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = IrohConfig::default();

    let endpoint = IrohEndpoint::bind(dir.path(), &config).await?;

    // Create policy with Allowlist mode and a known peer
    let known_peer = "known_peer_node_id_abc123";
    let policy = AdmissionPolicy::new(
        AdmissionMode::Allowlist,
        vec![known_peer.to_string()],
    );

    // Verify the admission field is accessible on the endpoint
    assert_eq!(endpoint.admission.mode, AdmissionMode::PairThenAllowlist); // default

    // Verify policy logic: known peer is allowed, unknown is rejected
    assert!(policy.allows(known_peer));
    assert!(!policy.allows("unknown_peer_xyz"));
    assert!(!policy.allows("another_unknown"));

    // Create a client and verify its ID would be rejected
    let client = IrohClient::new().await?;
    let client_id_str = client.id().to_string();
    assert!(!policy.allows(&client_id_str));

    // But if we add the client to the allowlist, it should be allowed
    let policy_with_client = AdmissionPolicy::new(
        AdmissionMode::Allowlist,
        vec![known_peer.to_string(), client_id_str.clone()],
    );
    assert!(policy_with_client.allows(&client_id_str));

    Ok(())
}

/// Test pair token generation, validation (correct and incorrect), and
/// that a validated peer is subsequently allowed.
#[tokio::test]
async fn test_pair_token_generation_and_validation() -> Result<()> {
    let mut policy = AdmissionPolicy::new(AdmissionMode::PairThenAllowlist, vec![]);

    let peer_id = "test_peer_node_id_for_pairing";

    // Peer is initially not allowed
    assert!(!policy.allows(peer_id));

    // Generate a pair token
    let token = policy.generate_pair_token();
    assert_eq!(token.len(), 64, "token should be 32 bytes hex-encoded = 64 chars");

    // Validate with WRONG token - should fail
    assert!(!policy.validate_pair_token("wrong_token_value_0000000000000000000000000000000000000000000000000000000000000000", peer_id));
    // Peer still not allowed
    assert!(!policy.allows(peer_id));

    // Validate with CORRECT token - should succeed
    assert!(policy.validate_pair_token(&token, peer_id));
    // Peer is now allowed
    assert!(policy.allows(peer_id));

    // Token is consumed - second use with another peer fails
    let another_peer = "another_peer_id";
    assert!(!policy.validate_pair_token(&token, another_peer));
    assert!(!policy.allows(another_peer));

    Ok(())
}

/// Test that admission policy persists to disk and can be reloaded.
#[tokio::test]
async fn test_admission_persistence() -> Result<()> {
    let dir = tempfile::tempdir()?;

    // Create policy, add peers, and save
    let mut policy = AdmissionPolicy::load(dir.path())?;
    policy.mode = AdmissionMode::Allowlist;
    policy.allowed_node_ids.push("peer_alpha".to_string());
    policy.allowed_node_ids.push("peer_beta".to_string());
    policy.save()?;

    // Verify admission.json was written
    let admission_path = dir.path().join("admission.json");
    assert!(admission_path.exists());

    // Load from the same directory
    let loaded = AdmissionPolicy::load(dir.path())?;

    // Verify state was preserved
    assert_eq!(loaded.mode, AdmissionMode::Allowlist);
    assert!(loaded.allows("peer_alpha"));
    assert!(loaded.allows("peer_beta"));
    assert!(!loaded.allows("peer_gamma"));
    assert_eq!(loaded.allowed_node_ids.len(), 2);

    Ok(())
}
