//! TCP listener for incoming JDC connections.
//!
//! This module provides the main listener that accepts connections from JDC
//! instances and receives ShareReport messages.
//!
//! NOTE: This is a simplified version using raw TCP. Full Noise/Sv2 framing
//! integration will be added in a future iteration.

use crate::config::Sv2Config;
use crate::error::{Error, Result};
use crate::sv2::{ShareReport, DIFFICULTY_SCALE};
use async_channel::Sender;
use binary_sv2::Decodable;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tracing::{debug, error, info, warn};

/// Size of ShareReport on the wire (90 bytes).
/// 33 (pubkey) + 32 (hash) + 8 (share_diff) + 1 (block) + 8 (ts) + 4 (ch) + 4 (seq)
pub const SHARE_REPORT_SIZE: usize = 90;

/// Event sent when a new share report is received.
#[derive(Debug, Clone)]
pub struct ShareReportEvent {
    /// Connection ID that sent the report
    pub connection_id: u64,
    /// The share report data
    pub report: ShareReportData,
}

/// Owned version of share report data for sending across channels.
#[derive(Debug, Clone)]
pub struct ShareReportData {
    /// Miner's compressed pubkey (33 bytes)
    pub pubkey: Vec<u8>,
    /// Share hash (32 bytes)
    pub share_hash: Vec<u8>,
    /// Share difficulty (as f64)
    pub share_difficulty: f64,
    /// Network difficulty (as f64) - set from NetworkDifficultyUpdate messages
    pub network_difficulty: f64,
    /// Whether a block was found
    pub block_found: bool,
    /// Unix timestamp
    pub timestamp: u64,
    /// Channel ID
    pub channel_id: u32,
    /// Sequence number
    pub sequence_number: u32,
}

impl ShareReportData {
    /// Create from ShareReport with a given network difficulty.
    pub fn from_report_with_difficulty(report: &ShareReport<'_>, network_difficulty: f64) -> Self {
        Self {
            pubkey: report.pubkey.inner_as_ref().to_vec(),
            share_hash: report.share_hash.inner_as_ref().to_vec(),
            share_difficulty: report.share_difficulty as f64 / DIFFICULTY_SCALE,
            network_difficulty,
            block_found: report.block_found,
            timestamp: report.timestamp,
            channel_id: report.channel_id,
            sequence_number: report.sequence_number,
        }
    }
}

impl<'a> From<&ShareReport<'a>> for ShareReportData {
    fn from(report: &ShareReport<'a>) -> Self {
        Self {
            pubkey: report.pubkey.inner_as_ref().to_vec(),
            share_hash: report.share_hash.inner_as_ref().to_vec(),
            share_difficulty: report.share_difficulty as f64 / DIFFICULTY_SCALE,
            // Network difficulty must be set separately via NetworkDifficultyUpdate
            network_difficulty: 0.0,
            block_found: report.block_found,
            timestamp: report.timestamp,
            channel_id: report.channel_id,
            sequence_number: report.sequence_number,
        }
    }
}

/// Sv2 listener that accepts connections from JDC instances.
pub struct Sv2Listener {
    /// Configuration for the Sv2 listener
    config: Sv2Config,
    /// Counter for assigning connection IDs
    connection_id_counter: AtomicU64,
    /// Shutdown broadcast sender
    shutdown_tx: broadcast::Sender<()>,
}

impl Sv2Listener {
    /// Create a new Sv2 listener with the given configuration.
    pub fn new(config: Sv2Config) -> Self {
        let (shutdown_tx, _) = broadcast::channel(1);
        Self {
            config,
            connection_id_counter: AtomicU64::new(1),
            shutdown_tx,
        }
    }

    /// Get a shutdown receiver for graceful shutdown.
    pub fn shutdown_receiver(&self) -> broadcast::Receiver<()> {
        self.shutdown_tx.subscribe()
    }

    /// Signal shutdown to all connections.
    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(());
    }

    /// Start listening for connections and processing share reports.
    ///
    /// Share reports are sent to the provided channel for processing by the mint.
    ///
    /// # Arguments
    /// * `share_report_tx` - Channel to send received share reports
    ///
    /// # Returns
    /// Returns when the listener is shut down or encounters a fatal error.
    pub async fn run(self: Arc<Self>, share_report_tx: Sender<ShareReportEvent>) -> Result<()> {
        let listen_addr = self.config.listen_address();
        info!("Starting Sv2 listener at {}", listen_addr);

        let listener = TcpListener::bind(&listen_addr).await.map_err(|e| {
            error!("Failed to bind Sv2 listener at {}: {}", listen_addr, e);
            Error::Io(e)
        })?;

        let mut shutdown_rx = self.shutdown_tx.subscribe();

        loop {
            tokio::select! {
                _ = shutdown_rx.recv() => {
                    info!("Sv2 listener received shutdown signal");
                    break;
                }
                accept_result = listener.accept() => {
                    match accept_result {
                        Ok((stream, peer_addr)) => {
                            let connection_id = self.connection_id_counter.fetch_add(1, Ordering::SeqCst);
                            info!(connection_id, %peer_addr, "New JDC connection");

                            // Spawn connection handler
                            let share_tx = share_report_tx.clone();
                            let mut shutdown = self.shutdown_tx.subscribe();

                            tokio::spawn(async move {
                                if let Err(e) = handle_connection(
                                    connection_id,
                                    stream,
                                    share_tx,
                                    &mut shutdown,
                                ).await {
                                    warn!(connection_id, "Connection ended with error: {}", e);
                                } else {
                                    debug!(connection_id, "Connection closed cleanly");
                                }
                            });
                        }
                        Err(e) => {
                            error!("Failed to accept connection: {}", e);
                        }
                    }
                }
            }
        }

        info!("Sv2 listener stopped");
        Ok(())
    }
}

/// Handle a single JDC connection.
async fn handle_connection(
    connection_id: u64,
    mut stream: TcpStream,
    share_tx: Sender<ShareReportEvent>,
    shutdown_rx: &mut broadcast::Receiver<()>,
) -> Result<()> {
    info!(connection_id, "Connection handler started");

    let mut buf = vec![0u8; SHARE_REPORT_SIZE];
    // Note: In the raw TCP listener, we don't receive NetworkDifficultyUpdate messages,
    // so network difficulty defaults to 1.0. The Noise listener properly handles updates.
    let current_network_difficulty: f64 = 1.0;

    loop {
        tokio::select! {
            _ = shutdown_rx.recv() => {
                info!(connection_id, "Connection shutdown requested");
                break;
            }
            read_result = stream.read_exact(&mut buf) => {
                match read_result {
                    Ok(_) => {
                        // Parse the share report using binary_sv2
                        match ShareReport::from_bytes(&mut buf.clone()) {
                            Ok(report) => {
                                debug!(
                                    connection_id,
                                    channel_id = report.channel_id,
                                    sequence_number = report.sequence_number,
                                    share_difficulty = report.share_difficulty_f64(),
                                    block_found = report.block_found,
                                    "Received share report"
                                );

                                let event = ShareReportEvent {
                                    connection_id,
                                    report: ShareReportData::from_report_with_difficulty(
                                        &report,
                                        current_network_difficulty,
                                    ),
                                };

                                if share_tx.send(event).await.is_err() {
                                    error!(connection_id, "Failed to send share report - channel closed");
                                    break;
                                }
                            }
                            Err(e) => {
                                warn!(connection_id, "Failed to parse share report: {:?}", e);
                            }
                        }
                    }
                    Err(e) => {
                        if e.kind() == std::io::ErrorKind::UnexpectedEof {
                            debug!(connection_id, "Connection closed by peer");
                        } else {
                            error!(connection_id, "Read error: {}", e);
                        }
                        break;
                    }
                }
            }
        }
    }

    info!(connection_id, "Connection handler ended");
    Ok(())
}
