//! Iroh endpoint for mobile pairing.
//!
//! Runs a persistent Iroh endpoint that accepts incoming connections from
//! the mobile companion app. Handles the `pair` RPC to validate tokens and
//! add mobile devices to the allowlist.

use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;

use ehash_iroh::admission::AdmissionPolicy;
use ehash_iroh::alpn::ALPN_EHASH_RPC_V1;
use ehash_iroh::config::IrohConfig;
use ehash_iroh::conn::{Connection, Endpoint};
use ehash_iroh::endpoint::IrohEndpoint;
use ehash_iroh::types::{PairAck, PairRequest, ServiceHealth};

/// Shared state for the pair service, accessible from the UI thread.
pub struct PairServiceState {
    pub admission: Mutex<AdmissionPolicy>,
    pub node_id: String,
    pub mint_node_id: String,
}

impl PairServiceState {
    /// Generate a new pair token registered with the admission policy.
    pub async fn generate_pair_token(&self) -> String {
        self.admission.lock().await.generate_pair_token()
    }
}

/// Start the pair service. Returns the shared state handle.
pub async fn start_pair_service(mint_node_id: &str) -> anyhow::Result<Arc<PairServiceState>> {
    let config_dir = forge_config_dir();
    let iroh_config = IrohConfig::default();

    let iroh_endpoint = IrohEndpoint::bind(&config_dir, &iroh_config).await?;
    let node_id = iroh_endpoint.node_id().to_string();

    let (endpoint, admission) = iroh_endpoint.into_parts();
    let state = Arc::new(PairServiceState {
        admission: Mutex::new(admission),
        node_id,
        mint_node_id: mint_node_id.to_string(),
    });

    let state_clone = Arc::clone(&state);
    tokio::spawn(accept_loop(endpoint, state_clone));

    Ok(state)
}

/// Accept loop: handle incoming connections from mobile devices.
async fn accept_loop(endpoint: Endpoint, state: Arc<PairServiceState>) {
    loop {
        let incoming = match endpoint.accept().await {
            Some(incoming) => incoming,
            None => break,
        };

        let state = Arc::clone(&state);
        tokio::spawn(async move {
            let mut accepting = match incoming.accept() {
                Ok(accepting) => accepting,
                Err(e) => {
                    tracing::debug!("Failed to accept connection: {e}");
                    return;
                }
            };

            let alpn = match accepting.alpn().await {
                Ok(alpn) => alpn,
                Err(e) => {
                    tracing::debug!("Failed to read ALPN: {e}");
                    return;
                }
            };

            if &alpn[..] != ALPN_EHASH_RPC_V1 {
                tracing::debug!("Rejecting connection with unknown ALPN: {:?}", String::from_utf8_lossy(&alpn));
                return;
            }

            let conn: Connection = match accepting.await {
                Ok(c) => c,
                Err(e) => {
                    tracing::debug!("Connection handshake failed: {e}");
                    return;
                }
            };

            let peer_id = conn.remote_id().to_string();
            tracing::info!(peer = %peer_id, "Incoming pairing connection");

            if let Err(e) = handle_connection(conn, &peer_id, &state).await {
                tracing::debug!(peer = %peer_id, "Connection handler error: {e}");
            }
        });
    }
}

/// Handle a single connection: read JSON-newline RPC requests.
async fn handle_connection(
    conn: Connection,
    peer_id: &str,
    state: &PairServiceState,
) -> anyhow::Result<()> {
    let (send, recv) = conn.accept_bi().await?;
    let mut reader = BufReader::new(recv);
    let mut send = send;

    let mut line = String::new();
    reader.read_line(&mut line).await?;

    let request: serde_json::Value = serde_json::from_str(line.trim())?;
    let method = request["method"].as_str().unwrap_or("");

    let response = match method {
        "pair" => {
            let params: PairRequest = serde_json::from_value(request["params"].clone())?;
            handle_pair(params, peer_id, state).await
        }
        _ => {
            serde_json::json!({ "error": format!("unknown method: {}", method) })
        }
    };

    let mut response_bytes = serde_json::to_vec(&response)?;
    response_bytes.push(b'\n');
    send.write_all(&response_bytes).await?;
    send.finish()?;

    Ok(())
}

/// Handle a pair request: validate token, add peer to allowlist.
async fn handle_pair(
    req: PairRequest,
    peer_id: &str,
    state: &PairServiceState,
) -> serde_json::Value {
    let mut admission = state.admission.lock().await;

    if admission.validate_pair_token(&req.pair_token, peer_id) {
        tracing::info!(peer = %peer_id, hpub = ?req.hpub, "Mobile device paired successfully");
        let mint_node_id = if state.mint_node_id.is_empty() {
            None
        } else {
            Some(state.mint_node_id.clone())
        };
        let ack = PairAck {
            daemon_name: "ehash-forge".to_string(),
            node_id: state.node_id.clone(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            status: ServiceHealth {
                service: "ehash-forge".to_string(),
                healthy: true,
                uptime_secs: 0,
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
            mint_node_id,
        };
        serde_json::to_value(ack).unwrap_or_default()
    } else {
        tracing::warn!(peer = %peer_id, "Pair token validation failed");
        serde_json::json!({ "error": "invalid or expired pair token" })
    }
}

fn forge_config_dir() -> std::path::PathBuf {
    directories::BaseDirs::new()
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            std::path::PathBuf::from(home).join(".config")
        })
        .join("ehash-forge")
}
