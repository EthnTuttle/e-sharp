//! TCP listener for incoming JDC connections.
//!
//! This module provides the main listener that accepts connections from JDC
//! instances and receives ShareReport/BlockFoundReport messages.
//!
//! NOTE: This is a simplified version using raw TCP. Full Noise/Sv2 framing
//! integration will be added in a future iteration.

use crate::config::Sv2Config;
use crate::error::{Error, Result};
use crate::sv2::{ShareReport, SHARE_REPORT_SIZE};
use async_channel::Sender;
use binary_sv2::Decodable;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tracing::{debug, error, info, warn};

/// Event sent when a new share report is received.
#[derive(Debug, Clone)]
pub struct ShareReportEvent {
    /// Connection ID that sent the report
    pub connection_id: u64,
    /// The share report data
    pub report: ShareReportData,
}

/// Event sent when a block is found.
/// This is separate from ShareReportEvent to trigger keyset rotation.
#[derive(Debug, Clone)]
pub struct BlockFoundEvent {
    /// Connection ID that sent the report
    pub connection_id: u64,
    /// Hash of the share that found the block (used as block identifier for now)
    /// Note: This isn't the actual block hash, but a unique identifier for this block find event.
    /// The actual block hash will be determined via chain tip tracking.
    pub share_hash: [u8; 32],
    /// Difficulty ratio of the share
    pub difficulty_ratio: f64,
    /// Miner's pubkey (33 bytes compressed)
    pub pubkey: Vec<u8>,
}

/// Event sent when a new chain tip is received.
/// This is used for keyset lifecycle management (confirmations, orphan detection).
#[derive(Debug, Clone)]
pub struct ChainTipUpdateEvent {
    /// Connection ID that sent the update
    pub connection_id: u64,
    /// Previous block hash (the new chain tip)
    pub prev_hash: [u8; 32],
    /// Absolute block height of the new chain tip, or
    /// [`ehash_sv2::HEIGHT_UNKNOWN`] if the sender could not derive it.
    pub height: u64,
    /// Compact target (nBits) of the new chain tip.
    ///
    /// Used to detect difficulty retargets so keysets can be rotated at epoch
    /// boundaries. Zero if the sender did not supply one.
    pub n_bits: u32,
}

/// Owned version of share report data for sending across channels.
///
/// This is the simplified format containing only what the mint needs:
/// - Who to credit (pubkey)
/// - Deduplication (share_hash)
/// - Reward calculation (difficulty_ratio, block_found)
#[derive(Debug, Clone)]
pub struct ShareReportData {
    /// Miner's compressed pubkey (33 bytes)
    pub pubkey: Vec<u8>,
    /// Share hash (32 bytes) - for deduplication
    pub share_hash: Vec<u8>,
    /// Pre-computed difficulty ratio: share_difficulty / network_difficulty
    pub difficulty_ratio: f64,
    /// Whether a block was found
    pub block_found: bool,
}

impl ShareReportData {
    /// Create from ShareReport message.
    pub fn from_share_report(report: &ShareReport<'_>) -> Self {
        Self {
            pubkey: report.pubkey.as_bytes().to_vec(),
            share_hash: report.share_hash.as_bytes().to_vec(),
            difficulty_ratio: report.difficulty_ratio(),
            block_found: false,
        }
    }

    /// Create from BlockFoundReport message.
    pub fn from_block_found_report(report: &crate::sv2::BlockFoundReport<'_>) -> Self {
        Self {
            pubkey: report.pubkey.as_bytes().to_vec(),
            share_hash: report.share_hash.as_bytes().to_vec(),
            difficulty_ratio: report.difficulty_ratio(),
            block_found: true,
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
                                    difficulty_ratio = report.difficulty_ratio(),
                                    "Received share report"
                                );

                                let event = ShareReportEvent {
                                    connection_id,
                                    report: ShareReportData::from_share_report(&report),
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
