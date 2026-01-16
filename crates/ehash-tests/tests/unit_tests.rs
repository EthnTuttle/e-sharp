//! Unit tests that don't require external binaries.
//!
//! These tests verify the test infrastructure itself works correctly.

use ehash_tests::assertions::{assert_contains, assert_eq_detailed, assert_ok, assert_some};
use ehash_tests::logging::{LogCapture, LogEntry, TestLogger};
use tempfile::tempdir;

#[test]
fn test_log_capture_basic() {
    let capture = LogCapture::new();

    capture.push(LogEntry {
        timestamp: "2024-01-01T00:00:00Z".to_string(),
        level: "INFO".to_string(),
        target: "test".to_string(),
        message: "Test message 1".to_string(),
    });

    capture.push(LogEntry {
        timestamp: "2024-01-01T00:00:01Z".to_string(),
        level: "ERROR".to_string(),
        target: "test".to_string(),
        message: "Test error".to_string(),
    });

    let entries = capture.entries();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].level, "INFO");
    assert_eq!(entries[1].level, "ERROR");
}

#[test]
fn test_log_capture_clear() {
    let capture = LogCapture::new();

    capture.push(LogEntry {
        timestamp: "now".to_string(),
        level: "INFO".to_string(),
        target: "test".to_string(),
        message: "Message".to_string(),
    });

    assert_eq!(capture.entries().len(), 1);

    capture.clear();

    assert_eq!(capture.entries().len(), 0);
}

#[test]
fn test_logger_initialization() {
    let tmp = tempdir().unwrap();
    let logger = TestLogger::init("test_logger_init", tmp.path());

    logger.section("Test Section");
    logger.info("Info message");
    logger.warn("Warning message");
    logger.debug("Debug message (may not show)");
    logger.complete(true);
}

#[test]
fn test_assert_contains_success() {
    assert_contains("hello world foo bar", "world", "basic contains test");
    assert_contains("multi\nline\nstring", "line", "multiline contains test");
}

#[test]
fn test_assert_eq_detailed_success() {
    assert_eq_detailed(&42, &42, "integer equality");
    assert_eq_detailed(&"hello", &"hello", "string equality");
    assert_eq_detailed(&vec![1, 2, 3], &vec![1, 2, 3], "vec equality");
}

#[test]
fn test_assert_ok_success() {
    let result: Result<i32, &str> = Ok(42);
    let value = assert_ok(result, "ok test");
    assert_eq!(value, 42);
}

#[test]
fn test_assert_some_success() {
    let option = Some("value");
    let value = assert_some(option, "some test");
    assert_eq!(value, "value");
}

#[test]
fn test_test_env_config_defaults() {
    use ehash_tests::fixtures::test_env::TestEnvConfig;

    let config = TestEnvConfig::default();
    assert!(!config.require_ehash);
    assert!(config.default_hpub.is_none());
    assert!(!config.keep_logs_on_success);
}
