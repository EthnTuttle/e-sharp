use std::collections::HashMap;
use std::sync::mpsc::Sender;

use eframe::egui;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{debug, error, warn};

use crate::channels::Event;
use crate::types::ServiceId;

/// Commands sent to the log tailer to register/unregister journalctl streams.
#[derive(Debug)]
pub enum TailerCommand {
    /// Start watching journal output for the given service unit.
    Watch { service: ServiceId, unit_name: String },
    /// Stop watching the journal output for the given service.
    Unwatch { service: ServiceId },
}

/// Runs the log tailing loop. Spawns journalctl processes for each watched service
/// and reads their stdout line-by-line, sending each line as an `Event::LogLine`.
pub async fn log_tailer_task(
    event_tx: Sender<Event>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<TailerCommand>,
    ctx: egui::Context,
) {
    let mut children: HashMap<ServiceId, Child> = HashMap::new();
    let mut readers: HashMap<ServiceId, BufReader<tokio::process::ChildStdout>> = HashMap::new();

    loop {
        // Drain any pending commands (non-blocking)
        loop {
            match cmd_rx.try_recv() {
                Ok(TailerCommand::Watch { service, unit_name }) => {
                    // Kill existing journalctl for this service if any
                    if let Some(mut old_child) = children.remove(&service) {
                        let _ = old_child.kill().await;
                    }
                    readers.remove(&service);

                    debug!("Tailer watching journalctl for unit {}", unit_name);

                    match Command::new("journalctl")
                        .args([
                            "--user-unit",
                            &unit_name,
                            "-f",
                            "-n",
                            "50",
                            "--no-pager",
                            "-o",
                            "cat",
                        ])
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::null())
                        .kill_on_drop(true)
                        .spawn()
                    {
                        Ok(mut child) => {
                            if let Some(stdout) = child.stdout.take() {
                                let reader = BufReader::new(stdout);
                                readers.insert(service, reader);
                                children.insert(service, child);
                            } else {
                                error!("journalctl for {} has no stdout", service.name());
                            }
                        }
                        Err(e) => {
                            error!("Failed to spawn journalctl for {}: {}", service.name(), e);
                        }
                    }
                }
                Ok(TailerCommand::Unwatch { service }) => {
                    debug!("Tailer unwatching {}", service.name());
                    readers.remove(&service);
                    if let Some(mut child) = children.remove(&service) {
                        let _ = child.kill().await;
                    }
                }
                Err(tokio_mpsc::error::TryRecvError::Empty) => break,
                Err(tokio_mpsc::error::TryRecvError::Disconnected) => {
                    // Clean up all children before exiting
                    for (_, mut child) in children.drain() {
                        let _ = child.kill().await;
                    }
                    return;
                }
            }
        }

        let mut any_lines = false;

        // Poll each reader for available lines (non-blocking read)
        let services: Vec<ServiceId> = readers.keys().copied().collect();
        for service in services {
            if let Some(reader) = readers.get_mut(&service) {
                let mut line = String::new();
                loop {
                    line.clear();
                    let read_result = tokio::time::timeout(
                        std::time::Duration::from_millis(1),
                        reader.read_line(&mut line),
                    )
                    .await;

                    match read_result {
                        Ok(Ok(0)) => {
                            // EOF — journalctl process exited
                            warn!("journalctl EOF for {}", service.name());
                            readers.remove(&service);
                            if let Some(mut child) = children.remove(&service) {
                                let _ = child.kill().await;
                            }
                            break;
                        }
                        Ok(Ok(_n)) => {
                            let trimmed = strip_ansi(line.trim_end());
                            if !trimmed.is_empty() {
                                let _ = event_tx.send(Event::LogLine {
                                    service,
                                    line: trimmed,
                                });
                                any_lines = true;
                            }
                        }
                        Ok(Err(e)) => {
                            warn!("Read error for {}: {}", service.name(), e);
                            readers.remove(&service);
                            if let Some(mut child) = children.remove(&service) {
                                let _ = child.kill().await;
                            }
                            break;
                        }
                        Err(_timeout) => {
                            // No data available right now, move to next service
                            break;
                        }
                    }
                }
            }
        }

        if any_lines {
            ctx.request_repaint();
        }

        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// Strip ANSI escape sequences from a string.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            // Skip until we hit a letter (end of escape sequence)
            for c2 in chars.by_ref() {
                if c2.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}
