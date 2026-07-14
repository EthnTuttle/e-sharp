//! Bitaxe device types and Translator discovery via Iroh mDNS.
//!
//! This module provides the data types needed to represent Bitaxe miners on
//! the local network, and functions to discover an ehash Translator via
//! Iroh's mDNS-based local address lookup.

use serde::{Deserialize, Serialize};

use crate::error::Error;
use ehash_iroh::IrohClient;
use iroh::EndpointId;

/// A Bitaxe device discovered on the local network.
#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct BitaxeDevice {
    pub hostname: String,
    pub ip: String,
    pub port: u16,
    pub model: String,
    pub hashrate: f64,
    pub firmware_version: String,
}

/// Full system info from the AxeOS /api/system/info endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct BitaxeSystemInfo {
    pub model: String,
    pub firmware_version: String,
    pub board_version: String,
    pub hashrate: f64,
    pub best_diff: f64,
    pub shares_accepted: u64,
    pub shares_rejected: u64,
    pub temp: f64,
    pub fan_percent: u16,
    pub voltage: u32,
    pub current: u32,
    pub frequency: u32,
    pub stratum_url: String,
    pub stratum_port: u16,
    pub stratum_user: String,
    pub ssid: String,
    pub wifi_rssi: i16,
    pub uptime_secs: u64,
    pub mac_address: String,
}

/// Request payload to configure a Bitaxe's stratum connection.
#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct ConfigureRequest {
    pub stratum_url: String,
    pub stratum_port: u16,
    pub stratum_user: String,
    pub stratum_password: String,
}

/// Information about a discovered ehash Translator on the LAN.
#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
pub struct TranslatorInfo {
    pub node_id: String,
    pub sv1_host: String,
    pub sv1_port: u16,
}

/// Result of decoding an Iroh NodeTicket from a QR code.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DecodedTicket {
    pub node_id: String,
    pub addresses: Vec<String>,
}

/// Decode an Iroh ticket string into its components.
///
/// In iroh 1.0, a "ticket" is an EndpointId (base32-encoded Ed25519 public key).
/// This function validates the ticket and returns the parsed EndpointId string.
/// The Android app uses this to get the NodeId for Iroh connection.
#[uniffi::export]
pub fn decode_node_ticket(ticket: &str) -> Result<DecodedTicket, Error> {
    let endpoint_id: EndpointId = ticket
        .parse()
        .map_err(|e| Error::InvalidQr(format!("Invalid endpoint ID in ticket: {e}")))?;
    Ok(DecodedTicket {
        node_id: endpoint_id.to_string(),
        addresses: Vec::new(),
    })
}

/// Result of querying a Translator's SV1 listen address.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Sv1Address {
    pub host: String,
    pub port: u16,
}

/// Discover an ehash Translator on the local network via Iroh mDNS.
///
/// Creates an ephemeral Iroh endpoint with mDNS discovery enabled, listens
/// for peers advertising themselves on the local network, and probes each
/// discovered peer by requesting its status. Only a peer that responds with
/// a valid `TranslatorStatus` is accepted.
///
/// Returns `None` if no Translator is found before the timeout expires.
#[uniffi::export]
pub fn discover_translator(timeout_ms: u32) -> Option<TranslatorInfo> {
    crate::android_init::runtime().block_on(discover_translator_inner(timeout_ms))
}

async fn discover_translator_inner(timeout_ms: u32) -> Option<TranslatorInfo> {
    use ehash_iroh::services::translator::TranslatorStatus;
    use iroh::endpoint::presets::N0;
    use iroh::Endpoint;
    use iroh_mdns_address_lookup::{DiscoveryEvent, MdnsAddressLookup};
    use n0_future::StreamExt;
    use tokio::time::{timeout, Duration};

    let duration = Duration::from_millis(timeout_ms as u64);

    // Build an ephemeral endpoint with N0 preset (includes DNS-based discovery).
    let endpoint = match Endpoint::builder(N0).bind().await {
        Ok(ep) => ep,
        Err(e) => {
            tracing::warn!("Failed to bind Iroh endpoint for discovery: {e}");
            return None;
        }
    };

    // Build the mDNS address lookup service — advertise=false since we are
    // only discovering, not serving.
    let mdns = match MdnsAddressLookup::builder()
        .advertise(false)
        .build(endpoint.id())
    {
        Ok(m) => m,
        Err(e) => {
            tracing::warn!("Failed to start mDNS discovery: {e}");
            return None;
        }
    };

    // Register mDNS with the endpoint's address lookup system so the endpoint
    // can resolve discovered peers.
    if let Ok(lookup) = endpoint.address_lookup() {
        lookup.add(mdns.clone());
    }

    // Subscribe to mDNS discovery events and wait for a peer.
    let mut events = mdns.subscribe().await;

    let result = timeout(duration, async {
        while let Some(event) = events.next().await {
            match event {
                DiscoveryEvent::Discovered { endpoint_info, .. } => {
                    let endpoint_id = endpoint_info.endpoint_id;
                    let node_id = endpoint_id.to_string();
                    tracing::info!(
                        node_id = %node_id,
                        "Discovered peer via mDNS, probing to verify Translator"
                    );

                    // Extract the first direct IP address as the SV1 host hint.
                    let sv1_host = match endpoint_info.data.ip_addrs().next() {
                        Some(addr) => addr.ip().to_string(),
                        None => {
                            tracing::debug!(
                                node_id = %node_id,
                                "Skipping peer with no direct IP address"
                            );
                            continue;
                        }
                    };

                    // Probe the peer: connect and send "get_status" to verify
                    // it is a Translator (not another Iroh app like JDC or Mint).
                    let probe = async {
                        let client = IrohClient::new().await.map_err(|e| {
                            tracing::debug!("Probe: failed to create IrohClient: {e}");
                            e
                        })?;
                        let conn = client.connect(endpoint_id).await.map_err(|e| {
                            tracing::debug!(node_id = %node_id, "Probe: failed to connect: {e}");
                            e
                        })?;
                        let (mut send, mut recv) = conn.open_bi().await.map_err(|e| {
                            tracing::debug!(node_id = %node_id, "Probe: failed to open stream: {e}");
                            e
                        })?;
                        send.write_all(b"get_status").await.map_err(|e| {
                            tracing::debug!(node_id = %node_id, "Probe: failed to send: {e}");
                            e
                        })?;
                        send.finish().map_err(|e| {
                            tracing::debug!(node_id = %node_id, "Probe: failed to finish: {e}");
                            e
                        })?;
                        let bytes = recv.read_to_end(64 * 1024).await.map_err(|e| {
                            tracing::debug!(node_id = %node_id, "Probe: failed to read: {e}");
                            e
                        })?;
                        serde_json::from_slice::<TranslatorStatus>(&bytes).map_err(|e| {
                            tracing::debug!(
                                node_id = %node_id,
                                "Probe: response is not a valid TranslatorStatus: {e}"
                            );
                            e
                        })?;
                        Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
                    };

                    // Give the probe 3 seconds — a non-responsive peer shouldn't
                    // eat the entire discovery timeout.
                    match timeout(Duration::from_secs(3), probe).await {
                        Ok(Ok(())) => {
                            tracing::info!(
                                node_id = %node_id,
                                "Peer verified as Translator via get_status probe"
                            );
                            return Some(TranslatorInfo {
                                node_id,
                                sv1_host,
                                // 0 indicates the port was not queried; call
                                // `get_translator_sv1_address` for the authoritative value.
                                sv1_port: 0,
                            });
                        }
                        Ok(Err(_)) => {
                            tracing::debug!(
                                node_id = %node_id,
                                "Peer is not a Translator, continuing discovery"
                            );
                            continue;
                        }
                        Err(_) => {
                            tracing::debug!(
                                node_id = %node_id,
                                "Probe timed out (3s), skipping peer"
                            );
                            continue;
                        }
                    }
                }
                DiscoveryEvent::Expired { .. } => continue,
                _ => continue,
            }
        }
        None
    })
    .await;

    match result {
        Ok(info) => info,
        Err(_) => {
            tracing::debug!("Translator mDNS discovery timed out after {timeout_ms}ms");
            None
        }
    }
}

/// Query the SV1 listen address from a Translator by its Iroh NodeId.
///
/// Connects to the Translator over Iroh RPC, requests its configuration via
/// `get_config`, and extracts the SV1 (Stratum V1) host and port that Bitaxe
/// miners should connect to.
///
/// NOTE: This is a byte-string RPC stub matching the pattern in `daemon.rs`.
/// It will be replaced by the typed irpc `EhashTranslatorService::GetConfig`
/// call once the Translator implements it.
#[uniffi::export]
pub fn get_translator_sv1_address(node_id: String) -> Result<Sv1Address, Error> {
    crate::android_init::runtime().block_on(get_translator_sv1_address_inner(node_id))
}

async fn get_translator_sv1_address_inner(node_id: String) -> Result<Sv1Address, Error> {
    use tokio::time::{timeout, Duration};

    let exchange = async {
        let client = IrohClient::new()
            .await
            .map_err(|e| Error::Discovery(format!("Failed to create IrohClient: {e}")))?;

        let endpoint_id: EndpointId = node_id
            .parse()
            .map_err(|e| {
                Error::Discovery(format!("Invalid Translator node_id '{node_id}': {e}"))
            })?;

        tracing::info!(target = %endpoint_id, "Connecting to Translator to query SV1 address");

        let conn = client
            .connect(endpoint_id)
            .await
            .map_err(|e| Error::Discovery(format!("Failed to connect to Translator: {e}")))?;

        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|e| {
                Error::Discovery(format!("Failed to open bi stream to Translator: {e}"))
            })?;

        // Request the Translator's config using the same RPC pattern as daemon.rs.
        // Aligns with EhashTranslatorService::GetConfig.
        send.write_all(b"get_config")
            .await
            .map_err(|e| Error::Discovery(format!("Failed to send config request: {e}")))?;

        send.finish()
            .map_err(|e| Error::Discovery(format!("Failed to finish send: {e}")))?;

        let response_bytes = recv
            .read_to_end(64 * 1024)
            .await
            .map_err(|e| Error::Discovery(format!("Failed to read config response: {e}")))?;

        // The Translator responds with a JSON object containing host and port.
        #[derive(Deserialize)]
        struct Sv1AddressResponse {
            host: String,
            port: u16,
        }

        let response: Sv1AddressResponse = serde_json::from_slice(&response_bytes)
            .map_err(|e| {
                Error::Discovery(format!("Failed to parse config response: {e}"))
            })?;

        Ok(Sv1Address { host: response.host, port: response.port })
    };

    timeout(Duration::from_secs(10), exchange)
        .await
        .map_err(|_| {
            Error::Discovery("Translator config request timed out after 10s".to_string())
        })?
}
