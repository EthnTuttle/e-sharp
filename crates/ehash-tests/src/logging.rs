//! Logging utilities for test output.
//!
//! Provides structured logging that captures all relevant context for debugging
//! test failures. Output is formatted for easy reading by both humans and AI.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Local};
use colored::Colorize;
use tracing_subscriber::{
    EnvFilter,
    fmt::{self, format::FmtSpan},
    layer::SubscriberExt,
    util::SubscriberInitExt,
};

/// Captured log entry with metadata.
#[derive(Debug, Clone, serde::Serialize)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: String,
    pub target: String,
    pub message: String,
}

/// Thread-safe log capture buffer.
#[derive(Debug, Clone, Default)]
pub struct LogCapture {
    entries: Arc<Mutex<Vec<LogEntry>>>,
}

impl LogCapture {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&self, entry: LogEntry) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.push(entry);
        }
    }

    pub fn entries(&self) -> Vec<LogEntry> {
        self.entries.lock().map(|e| e.clone()).unwrap_or_default()
    }

    pub fn clear(&self) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.clear();
        }
    }
}

/// Test logger that initializes tracing and captures output.
pub struct TestLogger {
    test_name: String,
    start_time: DateTime<Local>,
    logs_dir: PathBuf,
}

impl TestLogger {
    /// Initializes test logging.
    ///
    /// Call this at the start of each test to set up logging.
    pub fn init(test_name: &str, logs_dir: &Path) -> Self {
        // Create logs directory
        let _ = fs::create_dir_all(logs_dir);

        // Initialize tracing subscriber if not already done
        let _ = tracing_subscriber::registry()
            .with(
                EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| EnvFilter::new("debug,hyper=info,tokio=info")),
            )
            .with(
                fmt::layer()
                    .with_target(true)
                    .with_thread_ids(true)
                    .with_file(true)
                    .with_line_number(true)
                    .with_span_events(FmtSpan::CLOSE)
                    .compact(),
            )
            .try_init();

        let logger = Self {
            test_name: test_name.to_string(),
            start_time: Local::now(),
            logs_dir: logs_dir.to_path_buf(),
        };

        logger.log_test_start();
        logger
    }

    fn log_test_start(&self) {
        println!();
        println!("{}", "=".repeat(80).blue());
        println!(
            "{} {} {}",
            "TEST:".blue().bold(),
            self.test_name.white().bold(),
            format!("({})", self.start_time.format("%Y-%m-%d %H:%M:%S")).dimmed()
        );
        println!("{}", "=".repeat(80).blue());
        println!();
    }

    /// Logs a test section header.
    pub fn section(&self, name: &str) {
        println!();
        println!("{} {}", ">>>".cyan(), name.cyan().bold());
        println!();
    }

    /// Logs an info message.
    pub fn info(&self, msg: &str) {
        println!("{} {}", "[INFO]".green(), msg);
    }

    /// Logs a warning message.
    pub fn warn(&self, msg: &str) {
        println!("{} {}", "[WARN]".yellow(), msg);
    }

    /// Logs an error message.
    pub fn error(&self, msg: &str) {
        println!("{} {}", "[ERROR]".red().bold(), msg);
    }

    /// Logs a debug message (only in verbose mode).
    pub fn debug(&self, msg: &str) {
        if std::env::var("EHASH_TEST_VERBOSE").is_ok() {
            println!("{} {}", "[DEBUG]".dimmed(), msg.dimmed());
        }
    }

    /// Dumps service logs on test failure.
    pub fn dump_logs_on_failure(&self, service_logs: &HashMap<String, PathBuf>) {
        println!();
        println!("{}", "=".repeat(80).red());
        println!("{}", "SERVICE LOGS ON FAILURE".red().bold());
        println!("{}", "=".repeat(80).red());

        for (service, log_path) in service_logs {
            self.dump_service_log(service, log_path);
        }

        println!("{}", "=".repeat(80).red());
        println!();
    }

    /// Dumps a single service log.
    pub fn dump_service_log(&self, service: &str, log_path: &Path) {
        println!();
        println!("{} {}", "--- SERVICE:".red(), service.red().bold());
        println!("{} {}", "--- LOG FILE:".red(), log_path.display());
        println!();

        match fs::read_to_string(log_path) {
            Ok(content) => {
                let lines: Vec<&str> = content.lines().collect();
                let start = lines.len().saturating_sub(100); // Last 100 lines

                if start > 0 {
                    println!(
                        "{}",
                        format!("... ({} lines omitted, showing last 100)", start).dimmed()
                    );
                }

                for line in &lines[start..] {
                    // Highlight errors and warnings
                    if line.contains("ERROR") || line.contains("error") {
                        println!("{}", line.red());
                    } else if line.contains("WARN") || line.contains("warn") {
                        println!("{}", line.yellow());
                    } else {
                        println!("{}", line);
                    }
                }
            }
            Err(e) => {
                println!("{}", format!("Failed to read log file: {}", e).red());
            }
        }
    }

    /// Logs test completion.
    pub fn complete(&self, success: bool) {
        let duration = Local::now() - self.start_time;
        let duration_str = format!("{:.2}s", duration.num_milliseconds() as f64 / 1000.0);

        println!();
        println!("{}", "=".repeat(80).blue());
        if success {
            println!(
                "{} {} {} {}",
                "TEST:".blue().bold(),
                self.test_name.white().bold(),
                "PASSED".green().bold(),
                format!("({})", duration_str).dimmed()
            );
        } else {
            println!(
                "{} {} {} {}",
                "TEST:".blue().bold(),
                self.test_name.white().bold(),
                "FAILED".red().bold(),
                format!("({})", duration_str).dimmed()
            );
        }
        println!("{}", "=".repeat(80).blue());
        println!();
    }
}

/// Formats an error with full context for debugging.
pub fn format_error(error: &anyhow::Error) -> String {
    let mut output = String::new();

    output.push_str(&format!("{}\n", "ERROR DETAILS:".red().bold()));
    output.push_str(&format!("{}\n", "-".repeat(60)));

    // Main error
    output.push_str(&format!("{}: {}\n", "Error".red(), error));

    // Error chain
    let mut source = error.source();
    let mut depth = 1;
    while let Some(err) = source {
        output.push_str(&format!(
            "{}: {}\n",
            format!("Caused by [{}]", depth).yellow(),
            err
        ));
        source = err.source();
        depth += 1;
    }

    // Backtrace if available
    let backtrace = error.backtrace();
    let bt_str = format!("{}", backtrace);
    if !bt_str.contains("disabled") && !bt_str.is_empty() {
        output.push_str(&format!("\n{}\n", "Backtrace:".dimmed()));
        output.push_str(&bt_str);
    }

    output.push_str(&format!("{}\n", "-".repeat(60)));
    output
}

/// Formats a structured report for AI consumption.
pub fn format_ai_report(
    test_name: &str,
    error: Option<&anyhow::Error>,
    service_logs: &HashMap<String, String>,
) -> String {
    let mut report = serde_json::json!({
        "test_name": test_name,
        "timestamp": Local::now().to_rfc3339(),
        "status": if error.is_some() { "FAILED" } else { "PASSED" },
    });

    if let Some(err) = error {
        report["error"] = serde_json::json!({
            "message": err.to_string(),
            "chain": err.chain().map(|e| e.to_string()).collect::<Vec<_>>(),
        });
    }

    if !service_logs.is_empty() {
        report["service_logs"] = serde_json::json!(service_logs);
    }

    serde_json::to_string_pretty(&report).unwrap_or_else(|_| "Failed to serialize report".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_log_capture() {
        let capture = LogCapture::new();

        capture.push(LogEntry {
            timestamp: "2024-01-01T00:00:00".into(),
            level: "INFO".into(),
            target: "test".into(),
            message: "Test message".into(),
        });

        let entries = capture.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].message, "Test message");
    }

    #[test]
    fn test_logger_init() {
        let tmp = tempdir().unwrap();
        let logger = TestLogger::init("test_example", tmp.path());

        logger.info("This is an info message");
        logger.warn("This is a warning");
        logger.error("This is an error");
        logger.complete(true);
    }
}
