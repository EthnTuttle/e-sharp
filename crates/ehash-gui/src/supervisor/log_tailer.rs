use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use eframe::egui;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, SeekFrom};
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{debug, warn};

use crate::channels::SlotEvent;
use crate::types::{ServiceId, SlotId};

/// Commands sent to the log tailer to register/unregister files.
#[derive(Debug)]
pub enum TailerCommand {
    /// Start watching a log file for the given service.
    Watch { service: ServiceId, path: PathBuf },
    /// Stop watching the log file for the given service.
    Unwatch { service: ServiceId },
}

struct WatchedFile {
    path: PathBuf,
    offset: u64,
}

/// Runs the log tailing loop. Polls watched files every 250ms for new content
/// and sends each new line as a `SlotEvent::LogLine`.
pub async fn log_tailer_task(
    slot: SlotId,
    event_tx: Sender<SlotEvent>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<TailerCommand>,
    ctx: egui::Context,
) {
    let mut watched: HashMap<ServiceId, WatchedFile> = HashMap::new();
    let mut buf = Vec::with_capacity(8192);

    loop {
        // Drain any pending commands (non-blocking)
        loop {
            match cmd_rx.try_recv() {
                Ok(TailerCommand::Watch { service, path }) => {
                    // Start from end of file so we don't replay old content
                    let offset = std::fs::metadata(&path)
                        .map(|m| m.len())
                        .unwrap_or(0);
                    debug!("Tailer watching {:?} for {} at offset {}", path, service.name(), offset);
                    watched.insert(service, WatchedFile { path, offset });
                }
                Ok(TailerCommand::Unwatch { service }) => {
                    debug!("Tailer unwatching {}", service.name());
                    watched.remove(&service);
                }
                Err(tokio_mpsc::error::TryRecvError::Empty) => break,
                Err(tokio_mpsc::error::TryRecvError::Disconnected) => return,
            }
        }

        let mut any_lines = false;

        for (&service, wf) in watched.iter_mut() {
            match read_new_lines(&wf.path, wf.offset, &mut buf).await {
                Ok((new_offset, lines)) => {
                    if new_offset > wf.offset {
                        wf.offset = new_offset;
                        for line in lines {
                            let _ = event_tx.send(SlotEvent::LogLine {
                                slot,
                                service,
                                line,
                            });
                            any_lines = true;
                        }
                    }
                }
                Err(e) => {
                    // File might not exist yet if process hasn't started writing
                    debug!("Tailer read error for {}: {}", service.name(), e);
                }
            }
        }

        if any_lines {
            ctx.request_repaint();
        }

        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
}

/// Reads new bytes from `path` starting at `offset`, splits into lines,
/// and returns the new offset plus any complete lines found.
/// Incomplete trailing lines (no newline at end) are left for the next poll.
async fn read_new_lines(
    path: &PathBuf,
    offset: u64,
    buf: &mut Vec<u8>,
) -> std::io::Result<(u64, Vec<String>)> {
    let mut file = File::open(path).await?;
    let metadata = file.metadata().await?;
    let file_len = metadata.len();

    if file_len <= offset {
        // File hasn't grown (or was truncated)
        if file_len < offset {
            // File was truncated/rotated — reset to beginning
            return Ok((0, Vec::new()));
        }
        return Ok((offset, Vec::new()));
    }

    file.seek(SeekFrom::Start(offset)).await?;

    let to_read = (file_len - offset) as usize;
    buf.clear();
    buf.reserve(to_read);
    buf.resize(to_read, 0);

    let n = file.read_exact(&mut buf[..to_read]).await.map(|_| to_read).unwrap_or_else(|e| {
        // Partial read is acceptable
        warn!("Partial read: {}", e);
        0
    });

    if n == 0 {
        return Ok((offset, Vec::new()));
    }

    let data = &buf[..n];

    // Find last newline — only process up to that point.
    // Any trailing bytes after the last newline stay for next poll.
    let last_newline = data.iter().rposition(|&b| b == b'\n');

    let (processable, new_offset) = match last_newline {
        Some(pos) => (&data[..=pos], offset + pos as u64 + 1),
        None => {
            // No complete line yet, wait for more data
            return Ok((offset, Vec::new()));
        }
    };

    let text = String::from_utf8_lossy(processable);
    let lines: Vec<String> = text
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.to_string())
        .collect();

    Ok((new_offset, lines))
}
