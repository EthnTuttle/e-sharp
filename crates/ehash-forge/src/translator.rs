//! Translator service monitor.
//!
//! Checks systemctl --user status of ehash-translator.service and tails logs
//! for share count information.

use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui;
use tokio::process::Command;
use tracing::debug;

use crate::wallet_task::WalletEvent;

/// Status of the ehash-translator service.
#[derive(Debug, Clone, Default)]
pub struct TranslatorStatus {
    /// Whether the service is active/running.
    pub active: bool,
    /// Raw state string from systemctl (e.g., "active", "inactive", "failed").
    pub state: String,
    /// Recent log lines (last ~20).
    pub recent_logs: Vec<String>,
    /// Parsed share count from logs (if available).
    pub share_count: Option<u64>,
    /// Last error message (if any).
    pub error: Option<String>,
}

/// Background task that monitors the translator service.
pub async fn translator_monitor_task(
    event_tx: Sender<WalletEvent>,
    ctx: egui::Context,
) {
    let mut poll_interval = tokio::time::interval(Duration::from_secs(5));
    poll_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        poll_interval.tick().await;

        let status = check_translator_status().await;
        let _ = event_tx.send(WalletEvent::TranslatorStatus(status));
        ctx.request_repaint();
    }
}

/// Check the translator service status via systemctl --user.
async fn check_translator_status() -> TranslatorStatus {
    let state = match check_service_active().await {
        Ok(s) => s,
        Err(e) => {
            return TranslatorStatus {
                active: false,
                state: "unknown".to_string(),
                recent_logs: Vec::new(),
                share_count: None,
                error: Some(e),
            };
        }
    };

    let active = state == "active";

    // Fetch recent logs
    let (recent_logs, share_count) = fetch_recent_logs().await;

    TranslatorStatus {
        active,
        state,
        recent_logs,
        share_count,
        error: None,
    }
}

/// Run `systemctl --user is-active ehash-translator.service`.
async fn check_service_active() -> Result<String, String> {
    let output = Command::new("systemctl")
        .args(["--user", "is-active", "ehash-translator.service"])
        .output()
        .await
        .map_err(|e| format!("Failed to run systemctl: {}", e))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(stdout)
}

/// Fetch recent log lines from journalctl for the translator service.
async fn fetch_recent_logs() -> (Vec<String>, Option<u64>) {
    let output = match Command::new("journalctl")
        .args([
            "--user",
            "-u",
            "ehash-translator.service",
            "--no-pager",
            "-n",
            "20",
            "--output=short",
        ])
        .output()
        .await
    {
        Ok(o) => o,
        Err(e) => {
            debug!("Failed to fetch translator logs: {}", e);
            return (Vec::new(), None);
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<String> = stdout.lines().map(|l| l.to_string()).collect();

    // Try to parse share count from log lines
    let share_count = parse_share_count(&lines);

    (lines, share_count)
}

/// Parse share count from translator log lines.
///
/// Looks for patterns like "shares submitted: 42" or "share_count=42".
fn parse_share_count(lines: &[String]) -> Option<u64> {
    for line in lines.iter().rev() {
        // Common patterns in translator logs
        if let Some(count) = extract_share_count(line) {
            return Some(count);
        }
    }
    None
}

/// Try to extract a share count number from a single log line.
fn extract_share_count(line: &str) -> Option<u64> {
    // Pattern: "shares submitted: N" or "share_count=N" or "shares: N"
    let patterns = ["share_count=", "shares submitted: ", "shares: "];
    for pattern in patterns {
        if let Some(pos) = line.find(pattern) {
            let after = &line[pos + pattern.len()..];
            let num_str: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = num_str.parse::<u64>() {
                return Some(n);
            }
        }
    }
    None
}
