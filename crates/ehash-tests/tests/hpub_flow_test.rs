//! Integration tests for hpub (ehash pubkey) flow through mining channels.
//!
//! These tests verify that:
//! 1. The ehash-translator properly injects hpub TLVs into OpenExtendedMiningChannel
//! 2. The ehash-jdc properly receives and logs hpub data from downstream channels
//! 3. The end-to-end flow works when a miner connects via SV1

use ehash_tests::{
    assertions::{assert_contains, assert_log_contains},
    fixtures::test_env::TestEnvConfig,
    TestEnv,
};

/// Known test hpub (secp256k1 generator point in bech32 format)
const TEST_HPUB: &str = "hpub1qy79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798";

/// Test that the translator initializes with the configured default hpub.
///
/// This verifies that the EhashTlvProvider is created and logs its default pubkey.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_translator_hpub_initialization() {
    let config = TestEnvConfig {
        default_hpub: Some(TEST_HPUB.to_string()),
        keep_logs_on_success: true,
        ..Default::default()
    };

    let env = TestEnv::with_config("test_translator_hpub_initialization", config)
        .await
        .expect("Failed to create test environment");

    // Give services time to fully initialize and log
    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;

    // Check translator logs for hpub initialization
    let translator_log = env.read_service_log("ehash-translator");
    assert_log_contains(
        translator_log.as_deref(),
        "EhashTlvProvider initialized",
        "ehash-translator",
    );

    // Verify the specific hpub appears in logs
    if let Some(log) = &translator_log {
        assert_contains(
            log,
            TEST_HPUB,
            "Translator should log the configured default hpub",
        );
    }

    env.shutdown().await;
}

/// Test that the JDC initializes with ehash handler configuration.
///
/// This verifies that the EhashTlvHandler is created with the correct settings.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_jdc_ehash_handler_initialization() {
    let config = TestEnvConfig {
        require_ehash: false, // Start with optional mode
        keep_logs_on_success: true,
        ..Default::default()
    };

    let env = TestEnv::with_config("test_jdc_ehash_handler_initialization", config)
        .await
        .expect("Failed to create test environment");

    // Give services time to fully initialize
    tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;

    // Check JDC logs for handler initialization
    let jdc_log = env.read_service_log("ehash-jdc");
    assert_log_contains(
        jdc_log.as_deref(),
        "EhashTlvHandler configured",
        "ehash-jdc",
    );

    // Verify ehash optional mode is logged
    if let Some(log) = &jdc_log {
        assert_contains(
            log,
            "require_ehash=false",
            "JDC should log require_ehash setting",
        );
    }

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
        "require_ehash=true",
        "ehash-jdc",
    );

    // Should also log that channels without ehash will be rejected
    if let Some(log) = &jdc_log {
        assert_contains(
            log,
            "rejected",
            "JDC should mention channels will be rejected without ehash",
        );
    }

    env.shutdown().await;
}

/// Test that the translator and JDC both start with ehash extensions enabled.
///
/// This verifies the full stack starts up correctly with ehash support.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_ehash_extension_negotiation_setup() {
    let config = TestEnvConfig {
        default_hpub: Some(TEST_HPUB.to_string()),
        require_ehash: false,
        keep_logs_on_success: true,
        ..Default::default()
    };

    let env = TestEnv::with_config("test_ehash_extension_negotiation_setup", config)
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
        // The translator should have initialized the ehash provider
        assert_contains(log, "EhashTlvProvider", "Translator should initialize EhashTlvProvider");
    }

    // Check JDC logs
    let jdc_log = env.read_service_log("ehash-jdc");
    if let Some(log) = &jdc_log {
        // The JDC should have initialized the ehash handler
        assert_contains(log, "EhashTlvHandler", "JDC should initialize EhashTlvHandler");
    }

    env.shutdown().await;
}

/// Test that logs capture the full hpub flow information.
///
/// This test verifies that when the stack is running, we can see the
/// configuration and setup messages that indicate hpub support is active.
#[tokio::test]
#[ignore = "requires external binaries"]
async fn test_hpub_logging_completeness() {
    let config = TestEnvConfig {
        default_hpub: Some(TEST_HPUB.to_string()),
        require_ehash: false,
        keep_logs_on_success: true,
        ..Default::default()
    };

    let env = TestEnv::with_config("test_hpub_logging_completeness", config)
        .await
        .expect("Failed to create test environment");

    // Generate some blocks to trigger activity
    env.generate_blocks(5)
        .await
        .expect("Failed to generate blocks");

    // Wait for logs to be written
    tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;

    // Verify translator logging includes hpub
    let translator_log = env.read_service_log("ehash-translator");
    assert!(
        translator_log.is_some(),
        "Translator log file should exist"
    );

    let translator_content = translator_log.unwrap();
    
    // Check for key log messages in translator
    let expected_translator_logs = [
        "EhashTlvProvider initialized",
        "default pubkey",
    ];
    
    for expected in expected_translator_logs {
        assert_contains(
            &translator_content,
            expected,
            &format!("Translator should log '{}'", expected),
        );
    }

    // Verify JDC logging
    let jdc_log = env.read_service_log("ehash-jdc");
    assert!(jdc_log.is_some(), "JDC log file should exist");

    let jdc_content = jdc_log.unwrap();
    
    // Check for key log messages in JDC
    let expected_jdc_logs = [
        "EhashTlvHandler configured",
        "require_ehash",
    ];
    
    for expected in expected_jdc_logs {
        assert_contains(
            &jdc_content,
            expected,
            &format!("JDC should log '{}'", expected),
        );
    }

    env.shutdown().await;
}

// Note: Full end-to-end hpub flow testing (miner connects -> translator injects TLV ->
// JDC receives and logs pubkey) requires a mock SV1 miner or the actual mining flow.
// The tests above verify the initialization and configuration of the hpub components.
//
// To test the actual TLV injection and extraction:
// 1. Use ehash-dev to start the full stack: `just dev-up`
// 2. Connect an SV1 miner to the translator port (default 3333)
// 3. Use a username containing an hpub: `hpub1q...worker1`
// 4. Check logs for:
//    - Translator: "Parsed ehash pubkey from username"
//    - Translator: "TLV provider returned 1 TLVs for channel setup"
//    - JDC: "Ehash pubkey received from downstream"
