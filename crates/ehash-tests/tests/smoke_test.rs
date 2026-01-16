//! Smoke tests for the ehash stack.
//!
//! These tests verify basic functionality of the ehash development environment.

use ehash_tests::{TestEnv, fixtures::test_env::TestEnvConfig};

/// Test that the environment can start and stop cleanly.
///
/// This is the most basic test - if this fails, check:
/// 1. Are all required binaries (bitcoind, pool, jds, etc.) in PATH?
/// 2. Are the default ports available?
/// 3. Check the service logs for startup errors.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_environment_lifecycle() {
    let env = TestEnv::new("test_environment_lifecycle")
        .await
        .expect("Failed to create test environment");

    // Just verify we can get port info
    let ports = env.ports();
    assert!(ports.translator > 0, "Translator port should be assigned");
    assert!(ports.jdc > 0, "JDC port should be assigned");

    env.shutdown().await;
}

/// Test that block generation works.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_block_generation() {
    let env = TestEnv::new("test_block_generation")
        .await
        .expect("Failed to create test environment");

    // Generate some blocks
    env.generate_blocks(10)
        .await
        .expect("Failed to generate blocks");

    env.shutdown().await;
}

/// Test environment with ehash required.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_ehash_required_mode() {
    let config = TestEnvConfig {
        require_ehash: true,
        ..Default::default()
    };

    let env = TestEnv::with_config("test_ehash_required_mode", config)
        .await
        .expect("Failed to create test environment");

    let ports = env.ports();
    assert!(ports.jdc > 0, "JDC should be running");

    env.shutdown().await;
}

/// Test that logs are captured correctly.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_log_capture() {
    let config = TestEnvConfig {
        keep_logs_on_success: true,
        ..Default::default()
    };

    let env = TestEnv::with_config("test_log_capture", config)
        .await
        .expect("Failed to create test environment");

    // Check that we can read logs
    let logs_dir = env.logs_dir();
    assert!(logs_dir.exists(), "Logs directory should exist");

    // Try to read bitcoind log (should exist if bitcoind started)
    if let Some(log) = env.read_service_log("bitcoind") {
        assert!(!log.is_empty(), "Bitcoind log should not be empty");
    }

    env.shutdown().await;
}
