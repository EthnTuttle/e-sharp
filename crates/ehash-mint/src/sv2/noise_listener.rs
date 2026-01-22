//! Sv2 Noise-encrypted TCP listener for ehash messages.
//!
//! This module provides a proper Sv2-compliant listener that:
//! 1. Accepts TCP connections from JDC
//! 2. Performs Noise NX handshake as responder
//! 3. Receives encrypted Sv2 frames
//! 4. Decodes ShareReport and NetworkDifficultyUpdate messages

use crate::config::Sv2Config;
use crate::error::{Error, Result};
use crate::sv2::listener::{ShareReportData, ShareReportEvent};
use crate::sv2::{EhashMessage, DIFFICULTY_SCALE};

use async_channel::Sender;
use codec_sv2::{HandshakeRole, StandardNoiseDecoder, StandardSv2Frame, State};
use framing_sv2::framing::HandShakeFrame;
use noise_sv2::{Responder, ELLSWIFT_ENCODING_SIZE};
use std::convert::TryInto;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tracing::{debug, error, info, warn};

/// Certificate validity duration for Noise handshake (24 hours).
const CERT_VALIDITY_SECS: u64 = 86400;

/// Sv2 Noise listener that accepts encrypted connections from JDC.
pub struct NoiseSv2Listener {
    /// Configuration
    config: Sv2Config,
    /// Authority public key (32 bytes)
    authority_public_key: [u8; 32],
    /// Authority private key (32 bytes)
    authority_private_key: [u8; 32],
    /// Connection ID counter
    connection_id_counter: AtomicU64,
    /// Shutdown signal
    shutdown_tx: broadcast::Sender<()>,
    /// Running flag
    running: AtomicBool,
}

impl NoiseSv2Listener {
    /// Create a new Noise Sv2 listener.
    ///
    /// # Arguments
    /// * `config` - Sv2 configuration
    /// * `authority_public_key` - 32-byte authority public key (x-only)
    /// * `authority_private_key` - 32-byte authority private key
    pub fn new(
        config: Sv2Config,
        authority_public_key: [u8; 32],
        authority_private_key: [u8; 32],
    ) -> Self {
        let (shutdown_tx, _) = broadcast::channel(1);
        Self {
            config,
            authority_public_key,
            authority_private_key,
            connection_id_counter: AtomicU64::new(1),
            shutdown_tx,
            running: AtomicBool::new(false),
        }
    }

    /// Get a shutdown receiver.
    pub fn shutdown_receiver(&self) -> broadcast::Receiver<()> {
        self.shutdown_tx.subscribe()
    }

    /// Signal shutdown.
    pub fn shutdown(&self) {
        self.running.store(false, Ordering::SeqCst);
        let _ = self.shutdown_tx.send(());
    }

    /// Run the listener.
    pub async fn run(self: Arc<Self>, share_report_tx: Sender<ShareReportEvent>) -> Result<()> {
        let listen_addr = self.config.listen_address();
        info!("Starting Noise Sv2 listener at {}", listen_addr);

        let listener = TcpListener::bind(&listen_addr).await.map_err(|e| {
            error!("Failed to bind Noise Sv2 listener at {}: {}", listen_addr, e);
            Error::Io(e)
        })?;

        self.running.store(true, Ordering::SeqCst);
        let mut shutdown_rx = self.shutdown_tx.subscribe();

        while self.running.load(Ordering::SeqCst) {
            tokio::select! {
                _ = shutdown_rx.recv() => {
                    info!("Noise Sv2 listener received shutdown signal");
                    break;
                }
                accept_result = listener.accept() => {
                    match accept_result {
                        Ok((stream, peer_addr)) => {
                            let connection_id = self.connection_id_counter.fetch_add(1, Ordering::SeqCst);
                            info!(connection_id, %peer_addr, "New JDC connection");

                            // Create responder for this connection
                            let responder = match Responder::from_authority_kp(
                                &self.authority_public_key,
                                &self.authority_private_key,
                                Duration::from_secs(CERT_VALIDITY_SECS),
                            ) {
                                Ok(r) => r,
                                Err(e) => {
                                    error!(connection_id, "Failed to create Noise responder: {:?}", e);
                                    continue;
                                }
                            };

                            let share_tx = share_report_tx.clone();
                            let mut shutdown = self.shutdown_tx.subscribe();

                            tokio::spawn(async move {
                                if let Err(e) = handle_noise_connection(
                                    connection_id,
                                    stream,
                                    responder,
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

        info!("Noise Sv2 listener stopped");
        Ok(())
    }
}

/// Handle a single Noise-encrypted JDC connection.
async fn handle_noise_connection(
    connection_id: u64,
    mut stream: TcpStream,
    responder: Box<Responder>,
    share_tx: Sender<ShareReportEvent>,
    shutdown_rx: &mut broadcast::Receiver<()>,
) -> Result<()> {
    info!(connection_id, "Starting Noise handshake");

    // Split the stream for reading/writing
    let (mut reader, mut writer) = stream.split();

    // Initialize decoder for EhashMessage
    let mut decoder = StandardNoiseDecoder::<EhashMessage<'static>>::new();

    // Initialize state with responder role
    let mut state = State::initialized(HandshakeRole::Responder(responder.clone()));

    // Create a state for receiving handshake messages
    let mut initiator_state = State::not_initialized(&HandshakeRole::Responder(responder));

    // ===== Noise Handshake (Responder side) =====
    // Step 1: Receive initiator's ephemeral public key (64 bytes ElligatorSwift encoded)
    loop {
        // Read into decoder buffer
        let expected_len = decoder.writable_len();
        let mut buf = vec![0u8; expected_len];

        tokio::select! {
            _ = shutdown_rx.recv() => {
                info!(connection_id, "Shutdown during handshake");
                return Ok(());
            }
            read_result = reader.read_exact(&mut buf) => {
                match read_result {
                    Ok(_) => {
                        decoder.writable().copy_from_slice(&buf);

                        match decoder.next_frame(&mut initiator_state) {
                            Ok(frame) => {
                                debug!(connection_id, "Received first handshake message");

                                // Convert to handshake frame
                                let handshake_frame: HandShakeFrame = frame
                                    .try_into()
                                    .map_err(|_| Error::NoiseHandshake("Invalid handshake frame".to_string()))?;

                                // Extract payload
                                let payload: [u8; ELLSWIFT_ENCODING_SIZE] = handshake_frame
                                    .get_payload_when_handshaking()
                                    .try_into()
                                    .map_err(|_| Error::NoiseHandshake("Invalid handshake payload size".to_string()))?;

                                // Process step_1 - this returns (response, transport_state)
                                let (response, transport_state) = state
                                    .step_1(payload)
                                    .map_err(|e| Error::NoiseHandshake(format!("step_1 failed: {:?}", e)))?;

                                // Send response to initiator
                                let response_bytes = response.get_payload_when_handshaking();
                                writer.write_all(&response_bytes).await.map_err(Error::Io)?;
                                writer.flush().await.map_err(Error::Io)?;

                                debug!(connection_id, "Sent handshake response");

                                // Transition to transport mode
                                state = transport_state;
                                break;
                            }
                            Err(codec_sv2::Error::MissingBytes(_)) => {
                                // Need more bytes, continue reading
                                debug!(connection_id, "Waiting for more handshake bytes");
                            }
                            Err(e) => {
                                return Err(Error::NoiseHandshake(format!("Handshake decode error: {:?}", e)));
                            }
                        }
                    }
                    Err(e) => {
                        if e.kind() == std::io::ErrorKind::UnexpectedEof {
                            debug!(connection_id, "Connection closed during handshake");
                            return Ok(());
                        }
                        return Err(Error::Io(e));
                    }
                }
            }
        }
    }

    info!(connection_id, "Noise handshake complete, entering transport mode");

    // Reset decoder for transport mode
    let mut decoder = StandardNoiseDecoder::<EhashMessage<'static>>::new();

    // Track current network difficulty (updated via NetworkDifficultyUpdate messages)
    let mut current_network_difficulty: f64 = 1.0;

    // ===== Transport Mode - Receive encrypted ehash messages =====
    loop {
        let expected_len = decoder.writable_len();
        let mut buf = vec![0u8; expected_len];

        tokio::select! {
            _ = shutdown_rx.recv() => {
                info!(connection_id, "Shutdown signal received");
                break;
            }
            read_result = reader.read_exact(&mut buf) => {
                match read_result {
                    Ok(_) => {
                        decoder.writable().copy_from_slice(&buf);

                        match decoder.next_frame(&mut state) {
                            Ok(frame) => {
                                // Convert to Sv2Frame
                                let mut sv2_frame: StandardSv2Frame<EhashMessage<'static>> = frame
                                    .try_into()
                                    .map_err(|_| Error::Sv2Protocol("Failed to convert to Sv2Frame".to_string()))?;

                                // Get header info
                                let header = sv2_frame.get_header()
                                    .ok_or_else(|| Error::Sv2Protocol("Missing frame header".to_string()))?;

                                let msg_type = header.msg_type();
                                let ext_type = header.ext_type();

                                debug!(
                                    connection_id,
                                    msg_type = msg_type,
                                    ext_type = ext_type,
                                    "Received Sv2 frame"
                                );

                                // Parse payload into EhashMessage
                                let mut payload_bytes = sv2_frame.payload().to_vec();
                                let message: EhashMessage<'_> = (msg_type, payload_bytes.as_mut_slice())
                                    .try_into()
                                    .map_err(|e| Error::Sv2Protocol(format!("Failed to parse EhashMessage: {:?}", e)))?;

                                match message {
                                    EhashMessage::ShareReport(report) => {
                                        debug!(
                                            connection_id,
                                            channel_id = report.channel_id,
                                            share_difficulty = report.share_difficulty_f64(),
                                            block_found = report.block_found,
                                            "Received ShareReport"
                                        );

                                        // Create event with current network difficulty
                                        let event = ShareReportEvent {
                                            connection_id,
                                            report: ShareReportData {
                                                pubkey: report.pubkey.inner_as_ref().to_vec(),
                                                share_hash: report.share_hash.inner_as_ref().to_vec(),
                                                share_difficulty: report.share_difficulty as f64 / DIFFICULTY_SCALE,
                                                network_difficulty: current_network_difficulty,
                                                block_found: report.block_found,
                                                timestamp: report.timestamp,
                                                channel_id: report.channel_id,
                                                sequence_number: report.sequence_number,
                                            },
                                        };

                                        if share_tx.send(event).await.is_err() {
                                            error!(connection_id, "Failed to send share report - channel closed");
                                            break;
                                        }
                                    }
                                    EhashMessage::NetworkDifficultyUpdate(update) => {
                                        let new_diff = update.network_difficulty as f64 / DIFFICULTY_SCALE;
                                        info!(
                                            connection_id,
                                            old_difficulty = current_network_difficulty,
                                            new_difficulty = new_diff,
                                            block_height = update.block_height,
                                            "NetworkDifficultyUpdate received"
                                        );
                                        current_network_difficulty = new_diff;
                                    }
                                    EhashMessage::ShareReportAck(_) | EhashMessage::ShareReportError(_) => {
                                        // These are response messages - shouldn't receive them from JDC
                                        warn!(connection_id, "Received unexpected response message from JDC");
                                    }
                                }
                            }
                            Err(codec_sv2::Error::MissingBytes(_)) => {
                                // Need more bytes, continue reading
                            }
                            Err(e) => {
                                warn!(connection_id, "Frame decode error: {:?}", e);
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
