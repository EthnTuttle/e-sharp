//! Periodically polls a remote ehash daemon via Iroh RPC for status metrics.

use std::sync::mpsc::Sender;
use std::time::Duration;

use eframe::egui;
use tracing::{debug, warn};

use crate::channels::{RemoteMetrics, SlotEvent};
use crate::types::SlotId;

/// Polls a remote daemon every 10 seconds via Iroh, emitting RemoteMetrics events.
///
/// Connects to the given `node_id` using an ephemeral IrohClient. For now, since
/// the remote daemon does not implement the full RPC protocol yet, we only track
/// connection success/failure. On successful connection we send a single-byte
/// status request (0x01) and read back whatever is available.
#[cfg(feature = "iroh")]
pub async fn remote_poller_task(
    node_id: String,
    event_tx: Sender<SlotEvent>,
    slot: SlotId,
    ctx: egui::Context,
) {
    use ehash_iroh::{IrohClient, EndpointId};

    let endpoint_id: EndpointId = match node_id.parse() {
        Ok(id) => id,
        Err(e) => {
            warn!("Invalid remote node_id '{}': {}", node_id, e);
            // Emit a single disconnected metric and exit
            let _ = event_tx.send(SlotEvent::RemoteMetrics {
                slot,
                metrics: RemoteMetrics {
                    connected: false,
                    ..Default::default()
                },
            });
            ctx.request_repaint();
            return;
        }
    };

    // Create the Iroh client once; reuse across poll cycles
    let client = match IrohClient::new().await {
        Ok(c) => c,
        Err(e) => {
            warn!("Failed to create IrohClient for remote poller: {}", e);
            let _ = event_tx.send(SlotEvent::RemoteMetrics {
                slot,
                metrics: RemoteMetrics {
                    connected: false,
                    ..Default::default()
                },
            });
            ctx.request_repaint();
            return;
        }
    };

    let mut interval = tokio::time::interval(Duration::from_secs(10));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        interval.tick().await;

        let metrics = match client.connect(endpoint_id).await {
            Ok(conn) => {
                // Try to open a bi stream and send a status request byte
                match conn.open_bi().await {
                    Ok((mut send, mut recv)) => {
                        // Send status request: single byte 0x01
                        let write_result = send.write_all(&[0x01]).await;
                        let _ = send.finish();

                        if write_result.is_ok() {
                            // Read response (up to 256 bytes, best-effort)
                            let mut buf = vec![0u8; 256];
                            match tokio::time::timeout(
                                Duration::from_secs(5),
                                recv.read(&mut buf),
                            )
                            .await
                            {
                                Ok(Ok(Some(n))) if n > 0 => {
                                    debug!("Remote poller: got {} bytes from {}", n, node_id);
                                    // Future: parse response into full metrics
                                    RemoteMetrics {
                                        connected: true,
                                        ..Default::default()
                                    }
                                }
                                _ => {
                                    // Connected but no meaningful response yet
                                    RemoteMetrics {
                                        connected: true,
                                        ..Default::default()
                                    }
                                }
                            }
                        } else {
                            RemoteMetrics {
                                connected: true,
                                ..Default::default()
                            }
                        }
                    }
                    Err(e) => {
                        debug!("Remote poller: bi stream open failed: {}", e);
                        RemoteMetrics {
                            connected: true,
                            ..Default::default()
                        }
                    }
                }
            }
            Err(e) => {
                debug!("Remote poller: connection to {} failed: {}", node_id, e);
                RemoteMetrics {
                    connected: false,
                    ..Default::default()
                }
            }
        };

        let connected = metrics.connected;
        let _ = event_tx.send(SlotEvent::RemoteMetrics { slot, metrics });

        if connected {
            ctx.request_repaint();
        }
    }
}

/// Stub for when the iroh feature is not enabled.
#[cfg(not(feature = "iroh"))]
pub async fn remote_poller_task(
    _node_id: String,
    _event_tx: Sender<SlotEvent>,
    _slot: SlotId,
    _ctx: egui::Context,
) {
    // No-op: iroh feature not enabled
}
