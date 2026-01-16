//! Test assertion helpers with detailed output.
//!
//! These assertions provide detailed error messages and context
//! to make debugging failures easy.

use std::fmt::Debug;

use colored::Colorize;

/// Asserts that a condition is true, with a detailed message on failure.
#[macro_export]
macro_rules! assert_with_context {
    ($cond:expr, $($arg:tt)*) => {
        if !$cond {
            let msg = format!($($arg)*);
            panic!(
                "\n{}\n{}\n{}: {}\n{}: {}\n{}\n",
                "=".repeat(60).red(),
                "ASSERTION FAILED".red().bold(),
                "Condition".yellow(),
                stringify!($cond),
                "Message".yellow(),
                msg,
                "=".repeat(60).red(),
            );
        }
    };
}

/// Asserts two values are equal, with detailed diff on failure.
pub fn assert_eq_detailed<T: Debug + PartialEq>(left: &T, right: &T, context: &str) {
    if left != right {
        panic!(
            "\n{}\n{}\n{}: {}\n\n{}: {:?}\n\n{}: {:?}\n{}\n",
            "=".repeat(60).red(),
            "EQUALITY ASSERTION FAILED".red().bold(),
            "Context".yellow(),
            context,
            "Left".cyan(),
            left,
            "Right".cyan(),
            right,
            "=".repeat(60).red(),
        );
    }
}

/// Asserts a result is Ok, with detailed error on failure.
pub fn assert_ok<T, E: Debug>(result: Result<T, E>, context: &str) -> T {
    match result {
        Ok(v) => v,
        Err(e) => {
            panic!(
                "\n{}\n{}\n{}: {}\n{}: {:?}\n{}\n",
                "=".repeat(60).red(),
                "EXPECTED OK, GOT ERROR".red().bold(),
                "Context".yellow(),
                context,
                "Error".red(),
                e,
                "=".repeat(60).red(),
            );
        }
    }
}

/// Asserts a result is Err, with detailed value on failure.
pub fn assert_err<T: Debug, E>(result: Result<T, E>, context: &str) -> E {
    match result {
        Ok(v) => {
            panic!(
                "\n{}\n{}\n{}: {}\n{}: {:?}\n{}\n",
                "=".repeat(60).red(),
                "EXPECTED ERROR, GOT OK".red().bold(),
                "Context".yellow(),
                context,
                "Value".red(),
                v,
                "=".repeat(60).red(),
            );
        }
        Err(e) => e,
    }
}

/// Asserts an Option is Some, with context on failure.
pub fn assert_some<T>(option: Option<T>, context: &str) -> T {
    match option {
        Some(v) => v,
        None => {
            panic!(
                "\n{}\n{}\n{}: {}\n{}\n",
                "=".repeat(60).red(),
                "EXPECTED SOME, GOT NONE".red().bold(),
                "Context".yellow(),
                context,
                "=".repeat(60).red(),
            );
        }
    }
}

/// Asserts a string contains a substring.
pub fn assert_contains(haystack: &str, needle: &str, context: &str) {
    if !haystack.contains(needle) {
        // Find similar strings for helpful suggestions
        let lines: Vec<&str> = haystack.lines().collect();
        let similar: Vec<&str> = lines
            .iter()
            .filter(|line| {
                needle
                    .split_whitespace()
                    .any(|word| line.to_lowercase().contains(&word.to_lowercase()))
            })
            .take(3)
            .copied()
            .collect();

        let mut msg = format!(
            "\n{}\n{}\n{}: {}\n{}: \"{}\"\n",
            "=".repeat(60).red(),
            "STRING DOES NOT CONTAIN".red().bold(),
            "Context".yellow(),
            context,
            "Looking for".cyan(),
            needle,
        );

        if !similar.is_empty() {
            msg.push_str(&format!("\n{}:\n", "Similar lines found".yellow()));
            for line in similar {
                msg.push_str(&format!("  {}\n", line));
            }
        }

        msg.push_str(&format!("\n{}:\n{}\n", "Full content".dimmed(), haystack));
        msg.push_str(&format!("{}\n", "=".repeat(60).red()));

        panic!("{}", msg);
    }
}

/// Asserts a log file contains expected content.
pub fn assert_log_contains(log_content: Option<&str>, expected: &str, service: &str) {
    match log_content {
        Some(content) => {
            assert_contains(content, expected, &format!("{} log", service));
        }
        None => {
            panic!(
                "\n{}\n{}\n{}: {} log file not found or empty\n{}\n",
                "=".repeat(60).red(),
                "LOG FILE MISSING".red().bold(),
                "Service".yellow(),
                service,
                "=".repeat(60).red(),
            );
        }
    }
}

/// Formats a test failure report for AI consumption.
pub fn format_failure_report(
    test_name: &str,
    assertion: &str,
    expected: &str,
    actual: &str,
    logs: &[(String, String)],
) -> String {
    let report = serde_json::json!({
        "test_failure": {
            "test_name": test_name,
            "assertion": assertion,
            "expected": expected,
            "actual": actual,
        },
        "service_logs": logs.iter().map(|(name, content)| {
            serde_json::json!({
                "service": name,
                "last_100_lines": content.lines().rev().take(100).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"),
            })
        }).collect::<Vec<_>>(),
    });

    serde_json::to_string_pretty(&report).unwrap_or_else(|_| "Failed to format report".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_assert_contains_success() {
        assert_contains("hello world", "world", "greeting test");
    }

    #[test]
    #[should_panic(expected = "STRING DOES NOT CONTAIN")]
    fn test_assert_contains_failure() {
        assert_contains("hello world", "goodbye", "greeting test");
    }

    #[test]
    fn test_assert_some_success() {
        let result = assert_some(Some(42), "number test");
        assert_eq!(result, 42);
    }

    #[test]
    fn test_assert_ok_success() {
        let result: Result<i32, &str> = Ok(42);
        let value = assert_ok(result, "number test");
        assert_eq!(value, 42);
    }
}
