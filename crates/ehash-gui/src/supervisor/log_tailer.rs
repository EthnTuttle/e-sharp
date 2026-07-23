use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::Arc;

use eframe::egui;
use openssh::Session;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc as tokio_mpsc;
use tracing::{debug, error, warn};

use crate::channels::Event;
use crate::supervisor::ssh::{self, LogChild};
use crate::types::ServiceId;

/// A line-buffered reader over either a local `journalctl` child's stdout or a
/// remote SSH `journalctl -f` stream. Boxing unifies the two concrete stdout
/// types so the read loop is identical for both.
type LogReader = BufReader<Box<dyn AsyncRead + Unpin + Send>>;

/// Commands sent to the log tailer to register/unregister journal streams and
/// to hand it the (shared) remote SSH session.
#[derive(Debug)]
pub enum TailerCommand {
    /// Start watching local journal output for the given service unit.
    Watch { service: ServiceId, unit_name: String },
    /// Start watching remote journal output for the given service unit (streamed
    /// over the shared SSH session set via [`TailerCommand::SetRemoteSession`]).
    WatchRemote { service: ServiceId, unit_name: String },
    /// Stop watching the journal output for the given service.
    Unwatch { service: ServiceId },
    /// Install (or clear) the shared remote SSH session. `Some` (re)starts all
    /// remembered remote watches; `None` tears down remote streams (host down).
    SetRemoteSession(Option<Arc<Session>>),
}

/// Spawn a remote `journalctl -f` over the shared session, returning the live
/// child (which MUST be retained to keep the stream open) and a boxed reader.
async fn start_remote_stream(
    session: &Arc<Session>,
    unit_name: &str,
) -> Option<(LogChild, LogReader)> {
    match ssh::ssh_stream_logs(session, unit_name).await {
        Ok((child, stream)) => Some((
            child,
            BufReader::new(Box::new(stream) as Box<dyn AsyncRead + Unpin + Send>),
        )),
        Err(e) => {
            warn!("Failed to start remote log stream for {}: {}", unit_name, e);
            None
        }
    }
}

/// Runs the log tailing loop. Spawns journalctl processes (local) or SSH streams
/// (remote) for each watched service and reads their stdout line-by-line, sending
/// each line as an `Event::LogLine`.
pub async fn log_tailer_task(
    event_tx: Sender<Event>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<TailerCommand>,
    ctx: egui::Context,
) {
    // Local journalctl children, kept so we can kill() them on unwatch.
    let mut children: HashMap<ServiceId, Child> = HashMap::new();
    // Remote journalctl children. Retained to keep the stream open — dropping
    // one drops its mux session and EOFs (and thus SIGPIPE-terminates) the
    // remote follower, so removing from this map is how we tear a stream down.
    let mut remote_children: HashMap<ServiceId, LogChild> = HashMap::new();
    // Unified reader map: one boxed reader per watched service (local or remote).
    let mut readers: HashMap<ServiceId, LogReader> = HashMap::new();
    // Shared remote session (pushed by the supervisor) and the set of remote
    // units we want streamed — remembered so a (re)connect can restart them.
    let mut remote_session: Option<Arc<Session>> = None;
    let mut remote_watched: HashMap<ServiceId, String> = HashMap::new();

    loop {
        // Drain any pending commands (non-blocking)
        loop {
            match cmd_rx.try_recv() {
                Ok(TailerCommand::Watch { service, unit_name }) => {
                    // Kill existing journalctl for this service if any
                    if let Some(mut old_child) = children.remove(&service) {
                        let _ = old_child.kill().await;
                    }
                    remote_children.remove(&service);
                    readers.remove(&service);
                    remote_watched.remove(&service);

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
                                let reader = BufReader::new(
                                    Box::new(stdout) as Box<dyn AsyncRead + Unpin + Send>,
                                );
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
                Ok(TailerCommand::WatchRemote { service, unit_name }) => {
                    // Drop any prior stream for this service (local or remote).
                    if let Some(mut old_child) = children.remove(&service) {
                        let _ = old_child.kill().await;
                    }
                    remote_children.remove(&service);
                    readers.remove(&service);
                    remote_watched.insert(service, unit_name.clone());

                    debug!("Tailer watching remote journalctl for unit {}", unit_name);

                    // Start now if we have a session; otherwise it starts when
                    // SetRemoteSession(Some) arrives.
                    if let Some(session) = &remote_session {
                        if let Some((child, reader)) =
                            start_remote_stream(session, &unit_name).await
                        {
                            remote_children.insert(service, child);
                            readers.insert(service, reader);
                        }
                    }
                }
                Ok(TailerCommand::Unwatch { service }) => {
                    debug!("Tailer unwatching {}", service.name());
                    readers.remove(&service);
                    remote_watched.remove(&service);
                    // Dropping the remote child EOFs its stream and releases the
                    // mux channel (SIGPIPE-terminates the remote follower).
                    remote_children.remove(&service);
                    if let Some(mut child) = children.remove(&service) {
                        let _ = child.kill().await;
                    }
                }
                Ok(TailerCommand::SetRemoteSession(session)) => {
                    // Drop all live remote streams — they are tied to the previous
                    // session (or the host just went down). Dropping the children
                    // releases their mux channels.
                    for service in remote_watched.keys() {
                        readers.remove(service);
                        remote_children.remove(service);
                    }
                    remote_session = session;

                    // Re-start every remembered remote watch on the new session.
                    if let Some(session) = &remote_session {
                        debug!("Tailer got remote session; restarting {} remote stream(s)", remote_watched.len());
                        let watches: Vec<(ServiceId, String)> = remote_watched
                            .iter()
                            .map(|(s, u)| (*s, u.clone()))
                            .collect();
                        for (service, unit_name) in watches {
                            if let Some((child, reader)) =
                                start_remote_stream(session, &unit_name).await
                            {
                                remote_children.insert(service, child);
                                readers.insert(service, reader);
                            }
                        }
                    } else {
                        debug!("Tailer remote session cleared; remote streams torn down");
                    }
                }
                Err(tokio_mpsc::error::TryRecvError::Empty) => break,
                Err(tokio_mpsc::error::TryRecvError::Disconnected) => {
                    // Clean up all local children before exiting.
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
                            // EOF — journalctl process exited or SSH stream closed.
                            warn!("journal stream EOF for {}", service.name());
                            readers.remove(&service);
                            remote_children.remove(&service);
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
                            remote_children.remove(&service);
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

        // Reconcile remote streams: any watched remote unit that has a live
        // session but no active reader (initial start failed, or the stream
        // EOF'd while the session stayed up) gets (re)started. The 100ms loop
        // sleep below rate-limits retries.
        if let Some(session) = &remote_session {
            let missing: Vec<(ServiceId, String)> = remote_watched
                .iter()
                .filter(|(s, _)| !readers.contains_key(*s))
                .map(|(s, u)| (*s, u.clone()))
                .collect();
            for (service, unit_name) in missing {
                if let Some((child, reader)) = start_remote_stream(session, &unit_name).await {
                    debug!("Tailer restarted remote stream for {}", service.name());
                    remote_children.insert(service, child);
                    readers.insert(service, reader);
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
