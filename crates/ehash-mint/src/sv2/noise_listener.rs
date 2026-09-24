//! Sv2 Noise-encrypted TCP listener for ehash messages.
//!
//! This module provides a proper Sv2-compliant listener that:
//! 1. Accepts TCP connections from JDC
//! 2. Performs Noise NX handshake as responder
//! 3. Receives encrypted Sv2 frames
//! 4. Decodes ShareReport and BlockFoundReport messages
//!
//! # Wire Format
//!
//! After the Noise handshake, messages are standard Sv2 frames with:
//! - Extension type: 0x0100 (EHASH_EXTENSION_TYPE)
//! - Message type: 0x00 (ShareReport) or 0x01 (BlockFoundReport)
//! - Payload: 73 bytes (pubkey + share_hash + difficulty_ratio)
//!
//! # Structured Logging
//!
//! Key events are logged as JSON for integration testing:
//! - `ehash.connection.accepted` - New JDC connection
//! - `ehash.handshake.complete` - Noise handshake succeeded
//! - `ehash.report.received` - ShareReport/BlockFoundReport received
//! - `ehash.report.processed` - Report sent to processing channel

use crate::config::Sv2Config;
use crate::error::{Error, Result};
use crate::ldk;
use crate::sv2::listener::{
    BlockFoundEvent, ChainTipUpdateEvent, ShareReportData, ShareReportEvent,
};
use crate::sv2::EhashMessage;

use async_channel::Sender;
use binary_sv2::B0255;
use cdk_ldk_node::CdkLdkNode;
use codec_sv2::{
    HandshakeRole, NoiseEncoder, StandardEitherFrame, StandardNoiseDecoder, StandardSv2Frame, State,
};
use ehash_sv2::{MintConnectionSetup, EHASH_EXTENSION_TYPE, MSG_TYPE_MINT_CONNECTION_SETUP};
use framing_sv2::framing::{HandShakeFrame, Sv2Frame};
use noise_sv2::{Responder, ELLSWIFT_ENCODING_SIZE};
use std::convert::TryInto;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::broadcast;
use tracing::{debug, error, info, warn};

/// Get current Unix timestamp in seconds.
fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Log a structured JSON event for ehash integration testing.
macro_rules! ehash_log {
    ($event:expr, $($key:tt : $value:expr),* $(,)?) => {
        {
            let json = serde_json::json!({
                "event": $event,
                "ts": unix_timestamp(),
                $($key: $value),*
            });
            info!(target: "ehash_json", "{}", json);
        }
    };
}

/// Certificate validity duration for Noise handshake (24 hours).
const CERT_VALIDITY_SECS: u64 = 86400;

/// Default maximum concurrent connections (DoS protection).
#[cfg(test)]
const DEFAULT_MAX_CONNECTIONS: u32 = 4096;

/// Default handshake timeout in seconds (slowloris protection).
#[cfg(test)]
const DEFAULT_HANDSHAKE_TIMEOUT_SECS: u64 = 30;

/// Sv2 Noise listener that accepts encrypted connections from JDC.
///
/// This listener:
/// - Binds to a TCP socket and accepts incoming connections
/// - Performs Noise NX handshake as the responder
/// - Spawns a task per connection to handle message receiving
/// - Routes decoded ShareReport/BlockFoundReport messages to the processing channel
pub struct NoiseSv2Listener {
    /// Configuration
    config: Sv2Config,
    /// Authority public key (32 bytes, x-only)
    authority_public_key: [u8; 32],
    /// Authority private key (32 bytes)
    authority_private_key: [u8; 32],
    /// Connection ID counter
    connection_id_counter: AtomicU64,
    /// Active connection counter for DoS protection
    active_connections: AtomicU32,
    /// Shutdown signal sender
    shutdown_tx: broadcast::Sender<()>,
    /// Running flag
    running: AtomicBool,
}

impl NoiseSv2Listener {
    /// Create a new Noise Sv2 listener.
    ///
    /// # Arguments
    /// * `config` - Sv2 configuration (listen address, etc.)
    /// * `authority_public_key` - 32-byte authority public key (x-only secp256k1)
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
            active_connections: AtomicU32::new(0),
            shutdown_tx,
            running: AtomicBool::new(false),
        }
    }

    /// Get a shutdown receiver for coordinating shutdown.
    pub fn shutdown_receiver(&self) -> broadcast::Receiver<()> {
        self.shutdown_tx.subscribe()
    }

    /// Signal shutdown to the listener and all active connections.
    pub fn shutdown(&self) {
        self.running.store(false, Ordering::SeqCst);
        let _ = self.shutdown_tx.send(());
    }

    /// Check if the listener is running.
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Run the listener, accepting connections and processing messages.
    ///
    /// This method blocks until shutdown is signaled or a fatal error occurs.
    /// Share reports are sent to `share_report_tx` for processing by the mint.
    /// If `block_found_tx` is provided, block found events are also sent to that channel.
    /// If `chain_tip_tx` is provided, chain tip update events are sent to that channel.
    /// If `ldk_node` is provided, a `MintConnectionSetup` message is sent to each JDC after
    /// the Noise handshake, carrying a fresh coinbase scriptPubKey from the LDK wallet.
    pub async fn run(
        self: Arc<Self>,
        share_report_tx: Sender<ShareReportEvent>,
        block_found_tx: Option<Sender<BlockFoundEvent>>,
        chain_tip_tx: Option<Sender<ChainTipUpdateEvent>>,
        ldk_node: Option<Arc<CdkLdkNode>>,
    ) -> Result<()> {
        let listen_addr = self.config.listen_address();
        info!("Starting Noise Sv2 listener at {}", listen_addr);

        let listener = TcpListener::bind(&listen_addr).await.map_err(|e| {
            error!(
                "Failed to bind Noise Sv2 listener at {}: {}",
                listen_addr, e
            );
            Error::Io(e)
        })?;

        self.running.store(true, Ordering::SeqCst);
        let mut shutdown_rx = self.shutdown_tx.subscribe();

        info!(
            authority_pubkey = hex::encode(&self.authority_public_key),
            "Noise Sv2 listener ready"
        );

        while self.running.load(Ordering::SeqCst) {
            tokio::select! {
                biased;

                _ = shutdown_rx.recv() => {
                    info!("Noise Sv2 listener received shutdown signal");
                    break;
                }

                accept_result = listener.accept() => {
                    match accept_result {
                        Ok((stream, peer_addr)) => {
                            let connection_id = self.connection_id_counter.fetch_add(1, Ordering::SeqCst);
                            info!(connection_id, %peer_addr, "New JDC connection");
                            ehash_log!("ehash.connection.accepted",
                                "connection_id": connection_id,
                                "peer_addr": peer_addr.to_string()
                            );

                            // Connection limit check (DoS protection)
                            let max_conn = self.config.max_connections;
                            let current = self.active_connections.fetch_add(1, Ordering::Relaxed);
                            if current >= max_conn {
                                self.active_connections.fetch_sub(1, Ordering::Relaxed);
                                warn!(connection_id, current_connections = current, "Connection rejected: limit reached");
                                continue;
                            }

                            // Create a fresh responder for this connection
                            let responder = match Responder::from_authority_kp(
                                &self.authority_public_key,
                                &self.authority_private_key,
                                Duration::from_secs(CERT_VALIDITY_SECS),
                            ) {
                                Ok(r) => r,
                                Err(e) => {
                                    self.active_connections.fetch_sub(1, Ordering::Relaxed);
                                    error!(connection_id, "Failed to create Noise responder: {:?}", e);
                                    continue;
                                }
                            };

                            let share_tx = share_report_tx.clone();
                            let bf_tx = block_found_tx.clone();
                            let ct_tx = chain_tip_tx.clone();
                            let ldk = ldk_node.clone();
                            let mut shutdown = self.shutdown_tx.subscribe();

                            // Spawn connection handler task
                            let listener = Arc::clone(&self);
                            let hs_timeout = self.config.handshake_timeout_secs;
                            let min_diff_ratio = self.config.min_difficulty_ratio;
                            tokio::spawn(async move {
                                let (reader, writer) = stream.into_split();
                                let result = handle_noise_connection(
                                    connection_id,
                                    reader,
                                    writer,
                                    responder,
                                    share_tx,
                                    bf_tx,
                                    ct_tx,
                                    ldk,
                                    &mut shutdown,
                                    hs_timeout,
                                    min_diff_ratio,
                                ).await;

                                listener.active_connections.fetch_sub(1, Ordering::Relaxed);

                                match result {
                                    Ok(()) => {
                                        debug!(connection_id, "Connection closed cleanly");
                                    }
                                    Err(e) => {
                                        warn!(connection_id, error = %e, "Connection ended with error");
                                    }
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

        self.running.store(false, Ordering::SeqCst);
        info!("Noise Sv2 listener stopped");
        Ok(())
    }
}

/// Handle a single Noise-encrypted JDC connection.
///
/// This function:
/// 1. Performs the Noise NX handshake as responder
/// 2. Sends `MintConnectionSetup` with a fresh LDK coinbase address (if LDK is available)
/// 3. Enters transport mode and reads encrypted Sv2 frames
/// 4. Decodes ShareReport/BlockFoundReport/ChainTipUpdate messages
/// 5. Sends them to the appropriate processing channels
pub(crate) async fn handle_noise_connection<R, W>(
    connection_id: u64,
    mut reader: R,
    mut writer: W,
    responder: Box<Responder>,
    share_tx: Sender<ShareReportEvent>,
    block_found_tx: Option<Sender<BlockFoundEvent>>,
    chain_tip_tx: Option<Sender<ChainTipUpdateEvent>>,
    ldk_node: Option<Arc<CdkLdkNode>>,
    shutdown_rx: &mut broadcast::Receiver<()>,
    handshake_timeout_secs: u64,
    min_difficulty_ratio: f64,
) -> Result<()>
where
    R: tokio::io::AsyncRead + Unpin + Send,
    W: tokio::io::AsyncWrite + Unpin + Send,
{
    info!(connection_id, "Starting Noise handshake");

    // Initialize decoder for handshake phase
    let mut decoder = StandardNoiseDecoder::<EhashMessage<'static>>::new();

    // Create responder state for handshake
    let role = HandshakeRole::Responder(responder.clone());
    let mut state = State::initialized(role.clone());
    let mut initiator_state = State::not_initialized(&role);

    // Buffer for accumulating partial reads
    let mut frame_buf = Vec::new();
    let mut bytes_read = 0usize;

    // ===== Noise Handshake (Responder side) =====
    // As responder, we:
    // 1. Receive the initiator's ephemeral public key (64 bytes ElligatorSwift)
    // 2. Process it with step_1() which returns our response and transport state
    // 3. Send our response back to the initiator
    //
    // The handshake is wrapped in a timeout to protect against slowloris attacks.

    let transport_state = {
        let handshake_fut = async {
            loop {
                let expected_len = decoder.writable_len();

                // Resize buffer if needed
                if frame_buf.len() != expected_len {
                    frame_buf.resize(expected_len, 0);
                    bytes_read = 0;
                }

                // Read until we have enough bytes
                while bytes_read < expected_len {
                    tokio::select! {
                        biased;

                        _ = shutdown_rx.recv() => {
                            info!(connection_id, "Shutdown during handshake");
                            return Ok(None);
                        }

                        read_result = reader.read(&mut frame_buf[bytes_read..]) => {
                            match read_result {
                                Ok(0) => {
                                    debug!(connection_id, "Connection closed during handshake");
                                    return Ok(None);
                                }
                                Ok(n) => {
                                    bytes_read += n;
                                    debug!(connection_id, bytes_read, expected_len, "Handshake read progress");
                                }
                                Err(e) => {
                                    if e.kind() == std::io::ErrorKind::UnexpectedEof {
                                        debug!(connection_id, "Connection closed during handshake");
                                        return Ok(None);
                                    }
                                    return Err(Error::Io(e));
                                }
                            }
                        }
                    }
                }

                // Copy to decoder and try to decode
                decoder.writable().copy_from_slice(&frame_buf[..]);
                bytes_read = 0;

                match decoder.next_frame(&mut initiator_state) {
                    Ok(frame) => {
                        debug!(connection_id, "Received initiator handshake message");

                        // Convert to handshake frame
                        let handshake_frame: HandShakeFrame = frame.try_into().map_err(|_| {
                            Error::NoiseHandshake("Invalid handshake frame".to_string())
                        })?;

                        // Extract the ElligatorSwift-encoded ephemeral public key
                        let payload: [u8; ELLSWIFT_ENCODING_SIZE] = handshake_frame
                            .get_payload_when_handshaking()
                            .try_into()
                            .map_err(|_| {
                                Error::NoiseHandshake(format!(
                                    "Invalid handshake payload size: expected {}, got {}",
                                    ELLSWIFT_ENCODING_SIZE,
                                    handshake_frame.get_payload_when_handshaking().len()
                                ))
                            })?;

                        // Process step_1: generate response and transition to transport state
                        let (response_frame, transport_state) =
                            state.step_1(payload).map_err(|e| {
                                Error::NoiseHandshake(format!("Noise step_1 failed: {:?}", e))
                            })?;

                        // Send response to initiator
                        let response_bytes = response_frame.get_payload_when_handshaking();
                        writer.write_all(&response_bytes).await.map_err(Error::Io)?;
                        writer.flush().await.map_err(Error::Io)?;

                        debug!(
                            connection_id,
                            response_len = response_bytes.len(),
                            "Sent handshake response"
                        );

                        // Transition to transport mode
                        return Ok(Some(transport_state));
                    }
                    Err(codec_sv2::Error::MissingBytes(n)) => {
                        debug!(
                            connection_id,
                            missing_bytes = n,
                            "Need more handshake bytes"
                        );
                        // Continue reading
                    }
                    Err(e) => {
                        return Err(Error::NoiseHandshake(format!(
                            "Handshake decode error: {:?}",
                            e
                        )));
                    }
                }
            }
        };

        match tokio::time::timeout(Duration::from_secs(handshake_timeout_secs), handshake_fut).await
        {
            Ok(Ok(Some(ts))) => ts,
            Ok(Ok(None)) => return Ok(()), // Clean shutdown or peer disconnected
            Ok(Err(e)) => return Err(e),
            Err(_) => return Err(Error::NoiseHandshake("Handshake timed out".to_string())),
        }
    };
    state = transport_state;

    info!(
        connection_id,
        "Noise handshake complete, entering transport mode"
    );
    ehash_log!("ehash.handshake.complete",
        "connection_id": connection_id
    );

    // Send MintConnectionSetup with a fresh LDK coinbase address if available.
    // This gives the JDC the scriptPubKey to use for solo-mining coinbase outputs.
    if let Some(ref ldk) = ldk_node {
        match ldk::get_coinbase_script(ldk) {
            Ok(script) => {
                let script_bytes = script.as_bytes().to_vec();
                let script_len = script_bytes.len();
                match B0255::try_from(script_bytes) {
                    Ok(b0255) => {
                        let setup_msg = MintConnectionSetup::new(b0255);
                        let message: EhashMessage<'static> = setup_msg.into_static().into();
                        let mut encoder = NoiseEncoder::<EhashMessage<'static>>::new();
                        let frame: Sv2Frame<EhashMessage<'static>, _> = Sv2Frame::from_message(
                            message,
                            MSG_TYPE_MINT_CONNECTION_SETUP,
                            EHASH_EXTENSION_TYPE,
                            false,
                        )
                        .ok_or_else(|| {
                            Error::Sv2Protocol("MintConnectionSetup frame too large".to_string())
                        })?;
                        let buf = encoder.encode(frame.into(), &mut state).map_err(|e| {
                            Error::Sv2Protocol(format!(
                                "Failed to encode MintConnectionSetup: {:?}",
                                e
                            ))
                        })?;
                        writer.write_all(buf.as_ref()).await.map_err(Error::Io)?;
                        writer.flush().await.map_err(Error::Io)?;
                        info!(connection_id, script_len, "Sent MintConnectionSetup to JDC");
                        ehash_log!("ehash.setup.sent",
                            "connection_id": connection_id,
                            "script_len": script_len
                        );
                    }
                    Err(_) => {
                        warn!(
                            connection_id,
                            "Coinbase script too large for B0255 — skipping MintConnectionSetup"
                        );
                    }
                }
            }
            Err(e) => {
                warn!(
                    connection_id,
                    error = %e,
                    "LDK address unavailable — skipping MintConnectionSetup"
                );
            }
        }
    }

    // Reset decoder and buffer for transport mode
    let mut decoder = StandardNoiseDecoder::<EhashMessage<'static>>::new();
    let mut frame_buf = Vec::new();
    let mut bytes_read = 0usize;

    // ===== Transport Mode =====
    // Read encrypted Sv2 frames containing ehash messages
    loop {
        let expected_len = decoder.writable_len();

        // Resize buffer if needed
        if frame_buf.len() != expected_len {
            frame_buf.resize(expected_len, 0);
            bytes_read = 0;
        }

        // Read until we have enough bytes
        while bytes_read < expected_len {
            tokio::select! {
                biased;

                _ = shutdown_rx.recv() => {
                    info!(connection_id, "Shutdown signal received");
                    return Ok(());
                }

                read_result = reader.read(&mut frame_buf[bytes_read..]) => {
                    match read_result {
                        Ok(0) => {
                            debug!(connection_id, "Connection closed by peer");
                            return Ok(());
                        }
                        Ok(n) => {
                            bytes_read += n;
                        }
                        Err(e) => {
                            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                                debug!(connection_id, "Connection closed by peer (EOF)");
                                return Ok(());
                            }
                            error!(connection_id, error = %e, "Read error");
                            return Err(Error::Io(e));
                        }
                    }
                }
            }
        }

        // Copy to decoder and try to decode
        decoder.writable().copy_from_slice(&frame_buf[..]);
        bytes_read = 0;

        match decoder.next_frame(&mut state) {
            Ok(frame) => {
                // Process the decoded frame
                if let Err(e) = process_frame(
                    connection_id,
                    frame,
                    &share_tx,
                    block_found_tx.as_ref(),
                    chain_tip_tx.as_ref(),
                    min_difficulty_ratio,
                )
                .await
                {
                    warn!(connection_id, error = %e, "Failed to process frame");
                    // Continue processing other frames
                }
            }
            Err(codec_sv2::Error::MissingBytes(_)) => {
                // Need more data, continue reading
                continue;
            }
            Err(e) => {
                warn!(connection_id, error = ?e, "Frame decode error");
                // Non-fatal: continue trying to read more frames
            }
        }
    }
}

/// Process a decoded Sv2 frame containing an ehash message.
///
/// If `block_found_tx` is provided, block found events will be sent to that channel
/// in addition to the share report channel.
///
/// If `chain_tip_tx` is provided, chain tip update events will be sent to that channel.
async fn process_frame(
    connection_id: u64,
    frame: StandardEitherFrame<EhashMessage<'static>>,
    share_tx: &Sender<ShareReportEvent>,
    block_found_tx: Option<&Sender<BlockFoundEvent>>,
    chain_tip_tx: Option<&Sender<ChainTipUpdateEvent>>,
    min_difficulty_ratio: f64,
) -> Result<()> {
    // Convert to Sv2Frame
    let mut sv2_frame: StandardSv2Frame<EhashMessage<'static>> = frame
        .try_into()
        .map_err(|_| Error::Sv2Protocol("Failed to convert to Sv2Frame".to_string()))?;

    // Get header info for logging
    let header = sv2_frame
        .get_header()
        .ok_or_else(|| Error::Sv2Protocol("Missing frame header".to_string()))?;

    let msg_type = header.msg_type();
    let ext_type = header.ext_type();

    debug!(connection_id, msg_type, ext_type, "Processing Sv2 frame");

    // Parse payload into EhashMessage
    let mut payload_bytes = sv2_frame.payload().to_vec();
    let message: EhashMessage<'_> = (msg_type, payload_bytes.as_mut_slice())
        .try_into()
        .map_err(|e| Error::Sv2Protocol(format!("Failed to parse EhashMessage: {:?}", e)))?;

    // Create ShareReportData from the message
    let report_data = match &message {
        EhashMessage::ShareReport(report) => {
            let share_hash_hex = report.share_hash_hex();
            let pubkey_hex = report.pubkey_hex();
            debug!(
                connection_id,
                difficulty_ratio = report.difficulty_ratio(),
                pubkey = %pubkey_hex,
                "Received ShareReport"
            );
            ehash_log!("ehash.report.received",
                "connection_id": connection_id,
                "share_hash": share_hash_hex,
                "pubkey": pubkey_hex,
                "difficulty_ratio": report.difficulty_ratio(),
                "block_found": false
            );
            ShareReportData::from_share_report(report)
        }
        EhashMessage::BlockFoundReport(report) => {
            let share_hash_hex = report.share_hash_hex();
            let pubkey_hex = report.pubkey_hex();
            // Block found is noteworthy - log at info level
            info!(
                connection_id,
                difficulty_ratio = report.difficulty_ratio(),
                pubkey = %pubkey_hex,
                share_hash = %share_hash_hex,
                "Received BlockFoundReport"
            );
            ehash_log!("ehash.report.received",
                "connection_id": connection_id,
                "share_hash": share_hash_hex,
                "pubkey": pubkey_hex,
                "difficulty_ratio": report.difficulty_ratio(),
                "block_found": true
            );

            // Send block found event to trigger keyset rotation
            if let Some(bf_tx) = block_found_tx {
                let share_hash_bytes = report.share_hash.as_bytes();
                let mut share_hash = [0u8; 32];
                share_hash.copy_from_slice(share_hash_bytes);

                let block_event = BlockFoundEvent {
                    connection_id,
                    share_hash,
                    difficulty_ratio: report.difficulty_ratio(),
                    pubkey: report.pubkey.as_bytes().to_vec(),
                };

                if let Err(e) = bf_tx.send(block_event).await {
                    warn!(connection_id, error = %e, "Failed to send block found event");
                } else {
                    info!(connection_id, "Block found event sent to keyset manager");
                }
            }

            ShareReportData::from_block_found_report(report)
        }
        EhashMessage::RegisterChannelPubkey(_) => {
            // RegisterChannelPubkey is for translator→JDC communication, not for the mint.
            // If we receive it here, log and ignore.
            debug!(
                connection_id,
                "Ignoring RegisterChannelPubkey message (handled by JDC, not mint)"
            );
            return Ok(());
        }
        EhashMessage::ChainTipUpdate(update) => {
            // Chain tip update for keyset lifecycle tracking
            let prev_hash_hex = update.prev_hash_hex();
            info!(
                connection_id,
                height = update.height,
                n_bits = format_args!("0x{:08x}", update.n_bits),
                prev_hash = %prev_hash_hex,
                "Received ChainTipUpdate"
            );
            ehash_log!("ehash.chain_tip.received",
                "connection_id": connection_id,
                "height": update.height,
                "n_bits": update.n_bits,
                "prev_hash": prev_hash_hex
            );

            // Send chain tip update event if channel is provided
            if let Some(ct_tx) = chain_tip_tx {
                let event = ChainTipUpdateEvent {
                    connection_id,
                    prev_hash: update.prev_hash_array(),
                    height: update.height,
                    n_bits: update.n_bits,
                };

                if let Err(e) = ct_tx.send(event).await {
                    warn!(connection_id, error = %e, "Failed to send chain tip update event");
                } else {
                    debug!(
                        connection_id,
                        "Chain tip update event sent to keyset manager"
                    );
                }
            }

            return Ok(());
        }
        EhashMessage::MintConnectionSetup(_) => {
            // MintConnectionSetup is sent by the mint, not received in the read loop.
            // If we receive it here, something is wrong — ignore gracefully.
            warn!(
                connection_id,
                "Ignoring unexpected MintConnectionSetup in transport read loop"
            );
            return Ok(());
        }
    };

    // Reject non-finite or non-positive difficulty ratios (fund-safety gate).
    // The ratio is decoded verbatim from the wire (attacker/JDC-controlled), so
    // Infinity/NaN/<=0 values must never reach the issuance accounting path where
    // they would over-issue or wedge a miner's sub-floor buffer.
    if !report_data.difficulty_ratio.is_finite() || report_data.difficulty_ratio <= 0.0 {
        warn!(
            connection_id,
            difficulty_ratio = report_data.difficulty_ratio,
            "Share with non-finite or non-positive difficulty_ratio, dropped"
        );
        return Ok(());
    }

    // Reject shares below minimum difficulty ratio (DoS protection)
    if report_data.difficulty_ratio < min_difficulty_ratio {
        debug!(
            connection_id,
            difficulty_ratio = report_data.difficulty_ratio,
            min = min_difficulty_ratio,
            "Share below min_difficulty_ratio, dropped"
        );
        return Ok(());
    }

    // Send to processing channel
    let event = ShareReportEvent {
        connection_id,
        report: report_data.clone(),
    };

    share_tx.send(event).await.map_err(|_| Error::ChannelSend)?;

    ehash_log!("ehash.report.processed",
        "connection_id": connection_id,
        "share_hash": hex::encode(&report_data.share_hash[..8]),
        "block_found": report_data.block_found
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_noise_listener_creation() {
        let config = Sv2Config {
            listen_host: "127.0.0.1".to_string(),
            listen_port: 34266,
            authority_public_key: "0".repeat(64),
            authority_secret_key: "0".repeat(64),
            max_connections: DEFAULT_MAX_CONNECTIONS,
            handshake_timeout_secs: DEFAULT_HANDSHAKE_TIMEOUT_SECS,
            min_difficulty_ratio: 1e-11,
        };

        let pubkey = [0u8; 32];
        let privkey = [0u8; 32];

        let listener = NoiseSv2Listener::new(config, pubkey, privkey);
        assert!(!listener.is_running());
    }

    #[test]
    fn test_shutdown_signaling() {
        let config = Sv2Config {
            listen_host: "127.0.0.1".to_string(),
            listen_port: 34266,
            authority_public_key: "0".repeat(64),
            authority_secret_key: "0".repeat(64),
            max_connections: DEFAULT_MAX_CONNECTIONS,
            handshake_timeout_secs: DEFAULT_HANDSHAKE_TIMEOUT_SECS,
            min_difficulty_ratio: 1e-11,
        };

        let listener = NoiseSv2Listener::new(config, [0u8; 32], [0u8; 32]);
        let mut rx = listener.shutdown_receiver();

        listener.shutdown();

        // Should receive shutdown signal
        assert!(rx.try_recv().is_ok());
        assert!(!listener.is_running());
    }
}
