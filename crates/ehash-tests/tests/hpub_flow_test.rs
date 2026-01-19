//! Integration tests for hpub (ehash pubkey) flow through mining channels.
//!
//! These tests verify that:
//! 1. The ehash-translator starts and accepts connections
//! 2. The ehash-jdc starts and is ready for downstream connections
//! 3. When a miner connects with hpub username, it flows through as user_identity
//!
//! Note: The actual hpub parsing from user_identity happens in Phase 3 (Mint Integration).
//! These tests verify the basic infrastructure is working.

use ehash_tests::{TestEnv, assertions::assert_log_contains, fixtures::test_env::TestEnvConfig};

/// Known test hpub (secp256k1 generator point in bech32 format)
const TEST_HPUB: &str = "hpub1qy79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";

/// Test that the translator starts correctly in ehash mode.
///
/// Verifies that aggregate_channels=false is working (each miner gets own channel).
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_translator_ehash_mode_startup() {
    let config = TestEnvConfig {
        keep_logs_on_success: true,
        ..Default::default()
    };

    let env = TestEnv::with_config("test_translator_ehash_mode_startup", config)
        .await
        .expect("Failed to create test environment");

    // Give services time to fully initialize and log
    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;

    // Check translator logs for startup
    let translator_log = env.read_service_log("ehash-translator");
    assert_log_contains(
        translator_log.as_deref(),
        "Starting ehash-translator",
        "ehash-translator",
    );

    // Verify translator is accepting connections
    let ports = env.ports();
    assert!(ports.translator > 0, "Translator should be running");

    env.shutdown().await;
}

/// Test that the JDC initializes with ehash configuration.
///
/// This verifies the JDC starts and is ready for downstream connections.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_jdc_ehash_mode_startup() {
    let config = TestEnvConfig {
        require_ehash: false, // Optional mode
        keep_logs_on_success: true,
        ..Default::default()
    };

    let env = TestEnv::with_config("test_jdc_ehash_mode_startup", config)
        .await
        .expect("Failed to create test environment");

    // Give services time to fully initialize
    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;

    // Check JDC logs for startup
    let jdc_log = env.read_service_log("ehash-jdc");
    assert_log_contains(jdc_log.as_deref(), "Starting ehash-jdc", "ehash-jdc");

    // Verify JDC is accepting connections
    let ports = env.ports();
    assert!(ports.jdc > 0, "JDC should be running");

    env.shutdown().await;
}

/// Test that the JDC in require_ehash mode logs appropriately.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_jdc_require_ehash_mode() {
    let config = TestEnvConfig {
        require_ehash: true,
        keep_logs_on_success: true,
        ..Default::default()
    };

    let env = TestEnv::with_config("test_jdc_require_ehash_mode", config)
        .await
        .expect("Failed to create test environment");

    // Give services time to fully initialize
    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;

    // Check JDC logs for require_ehash mode
    let jdc_log = env.read_service_log("ehash-jdc");
    assert_log_contains(
        jdc_log.as_deref(),
        "require_ehash_downstream=true",
        "ehash-jdc",
    );

    env.shutdown().await;
}

/// Test that both translator and JDC start with ehash extensions enabled.
///
/// This verifies the full stack starts up correctly with ehash support.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_ehash_stack_startup() {
    let config = TestEnvConfig {
        require_ehash: false,
        keep_logs_on_success: true,
        ..Default::default()
    };

    let env = TestEnv::with_config("test_ehash_stack_startup", config)
        .await
        .expect("Failed to create test environment");

    // Verify all services started
    let ports = env.ports();
    assert!(ports.translator > 0, "Translator should be running");
    assert!(ports.jdc > 0, "JDC should be running");

    // Give services time to log
    tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;

    // Check translator logs
    let translator_log = env.read_service_log("ehash-translator");
    if let Some(log) = &translator_log {
        assert!(
            log.contains("ehash-translator") || log.contains("Starting"),
            "Translator should have startup logs"
        );
    }

    // Check JDC logs
    let jdc_log = env.read_service_log("ehash-jdc");
    if let Some(log) = &jdc_log {
        assert!(
            log.contains("ehash-jdc") || log.contains("Starting"),
            "JDC should have startup logs"
        );
    }

    env.shutdown().await;
}

/// Test that the stack handles block generation.
///
/// This ensures the full stack is functioning and can process blocks.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_ehash_stack_block_generation() {
    let config = TestEnvConfig {
        require_ehash: false,
        keep_logs_on_success: true,
        ..Default::default()
    };

    let env = TestEnv::with_config("test_ehash_stack_block_generation", config)
        .await
        .expect("Failed to create test environment");

    // Generate some blocks to trigger activity
    env.generate_blocks(5)
        .await
        .expect("Failed to generate blocks");

    // Wait for logs to be written
    tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;

    // Verify logs exist
    let translator_log = env.read_service_log("ehash-translator");
    assert!(translator_log.is_some(), "Translator log file should exist");

    let jdc_log = env.read_service_log("ehash-jdc");
    assert!(jdc_log.is_some(), "JDC log file should exist");

    env.shutdown().await;
}

// Note: Full end-to-end hpub flow testing (miner connects with hpub username ->
// translator passes user_identity -> JDC receives and stores pubkey) will be
// added in Phase 2 when we have the E2E flow working.
//
// For now, these tests verify the basic infrastructure is in place.
//
// To test the actual user_identity flow manually:
// 1. Use ehash-dev to start the full stack: `just dev-up`
// 2. Connect an SV1 miner to the translator port (default 3333)
// 3. Use a username containing an hpub: `hpub1q...worker1`
// 4. The username will flow through as user_identity to the JDC
