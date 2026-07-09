use crate::error::Error;
use crate::types::{MiningStatus, PairAck};

use ehash_iroh::IrohClient;
use iroh::EndpointId;
use tokio::io::{AsyncBufReadExt, BufReader};

/// Result of a harvest request to the forge.
#[derive(Debug, Clone, uniffi::Record)]
pub struct HarvestResult {
    /// The cashuB token string, if any tokens were available.
    pub token: Option<String>,
    /// Amount of ehash harvested (0 if nothing available).
    pub amount: u64,
}

/// Connection to an ehash daemon over Iroh P2P.
pub struct DaemonConnection {
    client: Option<IrohClient>,
    node_id: String,
    connected: bool,
}

impl DaemonConnection {
    pub fn new(node_id: String) -> Self {
        Self {
            client: None,
            node_id,
            connected: false,
        }
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// Create an IrohClient and connect to the stored node_id.
    pub async fn connect(&mut self) -> Result<(), Error> {
        tracing::info!(node_id = %self.node_id, "Creating IrohClient and connecting to daemon");

        let client = IrohClient::new()
            .await
            .map_err(|e| Error::Connection(format!("Failed to create IrohClient: {e}")))?;

        // Parse the node_id into an EndpointId to verify it is valid.
        let _endpoint_id: EndpointId = self
            .node_id
            .parse()
            .map_err(|e| Error::Connection(format!("Invalid node_id '{}': {e}", self.node_id)))?;

        tracing::info!(
            client_id = %client.id(),
            target_node_id = %self.node_id,
            "IrohClient created, connection ready"
        );

        self.client = Some(client);
        self.connected = true;
        Ok(())
    }

    /// Pair with the daemon using a one-time pair token and mining identity public key.
    pub async fn pair(&self, pair_token: &str, hpub: &str) -> Result<PairAck, Error> {
        if !self.connected {
            return Err(Error::Connection("Not connected".to_string()));
        }

        let client = self
            .client
            .as_ref()
            .ok_or_else(|| Error::Connection("Client not initialized".to_string()))?;

        let endpoint_id: EndpointId = self
            .node_id
            .parse()
            .map_err(|e| Error::Connection(format!("Invalid node_id: {e}")))?;

        tracing::info!(
            pair_token = %pair_token,
            hpub = %hpub,
            target = %endpoint_id,
            "Sending pair request to daemon"
        );

        // Establish a connection to the daemon.
        let conn = client
            .connect(endpoint_id)
            .await
            .map_err(|e| Error::Pairing(format!("Failed to connect for pairing: {e}")))?;

        // Build the pair request using ehash-iroh types.
        let iroh_request = ehash_iroh::PairRequest {
            pair_token: pair_token.to_string(),
            client_node_id: client.id().to_string(),
            hpub: Some(hpub.to_string()),
        };

        // Serialize and send over the connection.
        let request_bytes = serde_json::to_vec(&iroh_request)
            .map_err(|e| Error::Pairing(format!("Failed to serialize pair request: {e}")))?;

        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|e| Error::Pairing(format!("Failed to open bi stream: {e}")))?;

        send.write_all(&request_bytes)
            .await
            .map_err(|e| Error::Pairing(format!("Failed to send pair request: {e}")))?;

        send.finish()
            .map_err(|e| Error::Pairing(format!("Failed to finish send: {e}")))?;

        let response_bytes = recv
            .read_to_end(64 * 1024)
            .await
            .map_err(|e| Error::Pairing(format!("Failed to read pair response: {e}")))?;

        let iroh_ack: ehash_iroh::PairAck = serde_json::from_slice(&response_bytes)
            .map_err(|e| Error::Pairing(format!("Failed to deserialize pair ack: {e}")))?;

        Ok(PairAck::from(iroh_ack))
    }

    /// Query current mining status from the daemon.
    pub async fn get_mining_status(&self) -> Result<MiningStatus, Error> {
        if !self.connected {
            return Err(Error::Connection("Not connected".to_string()));
        }

        let client = self
            .client
            .as_ref()
            .ok_or_else(|| Error::Connection("Client not initialized".to_string()))?;

        let endpoint_id: EndpointId = self
            .node_id
            .parse()
            .map_err(|e| Error::Connection(format!("Invalid node_id: {e}")))?;

        tracing::info!(target = %endpoint_id, "Requesting mining status from daemon");

        let conn = client
            .connect(endpoint_id)
            .await
            .map_err(|e| Error::Daemon(format!("Failed to connect for status: {e}")))?;

        // Send a status request (simple request type indicator).
        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|e| Error::Daemon(format!("Failed to open bi stream: {e}")))?;

        send.write_all(b"get_mining_status")
            .await
            .map_err(|e| Error::Daemon(format!("Failed to send status request: {e}")))?;

        send.finish()
            .map_err(|e| Error::Daemon(format!("Failed to finish send: {e}")))?;

        let response_bytes = recv
            .read_to_end(64 * 1024)
            .await
            .map_err(|e| Error::Daemon(format!("Failed to read status response: {e}")))?;

        let iroh_status: ehash_iroh::MiningStatus = serde_json::from_slice(&response_bytes)
            .map_err(|e| Error::Daemon(format!("Failed to deserialize mining status: {e}")))?;

        Ok(MiningStatus::from(iroh_status))
    }

    /// Disconnect from the daemon and release the IrohClient.
    pub fn disconnect(&mut self) {
        tracing::info!(node_id = %self.node_id, "Disconnecting from daemon");
        self.client = None;
        self.connected = false;
    }
}

// --- UniFFI exported free functions ---

/// Harvest available tokens from the forge.
///
/// Connects to the forge's pair service using JSON-newline RPC and sends
/// a `harvest` request. The forge returns a cashuB token if tokens are available.
#[uniffi::export]
pub async fn harvest_from_forge(forge_node_id: String) -> Result<HarvestResult, Error> {
    tracing::info!(forge = %forge_node_id, "Harvesting tokens from forge");

    let client = IrohClient::new()
        .await
        .map_err(|e| Error::Connection(format!("Failed to create IrohClient: {e}")))?;

    let endpoint_id: EndpointId = forge_node_id
        .parse()
        .map_err(|e| Error::Connection(format!("Invalid forge node_id '{}': {e}", forge_node_id)))?;

    let conn = client
        .connect(endpoint_id)
        .await
        .map_err(|e| Error::Daemon(format!("Failed to connect to forge: {e}")))?;

    let (mut send, recv) = conn
        .open_bi()
        .await
        .map_err(|e| Error::Daemon(format!("Failed to open bidi stream to forge: {e}")))?;

    // Build JSON-newline RPC request (same protocol as pair_service expects)
    let request = serde_json::json!({
        "method": "harvest",
        "params": null,
    });
    let mut bytes = serde_json::to_vec(&request)
        .map_err(|e| Error::Serialization(e.to_string()))?;
    bytes.push(b'\n');

    send.write_all(&bytes)
        .await
        .map_err(|e| Error::Daemon(format!("Failed to send harvest request: {e}")))?;
    send.finish()
        .map_err(|e| Error::Daemon(format!("Failed to finish send: {e}")))?;

    // Read JSON-newline response
    let mut reader = BufReader::new(recv);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .await
        .map_err(|e| Error::Daemon(format!("Failed to read harvest response: {e}")))?;

    if line.is_empty() {
        return Err(Error::Daemon("Empty response from forge".to_string()));
    }

    let response: serde_json::Value = serde_json::from_str(line.trim())?;

    // Check for error
    if let Some(err) = response.get("error") {
        return Err(Error::Daemon(format!("Forge harvest error: {}", err)));
    }

    // Parse result: {"result": {"token": "cashuB...", "amount": N}}
    let result = response
        .get("result")
        .ok_or_else(|| Error::Daemon("Missing 'result' in harvest response".to_string()))?;

    let token = result
        .get("token")
        .and_then(|t| t.as_str())
        .map(|s| s.to_string());

    let amount = result
        .get("amount")
        .and_then(|a| a.as_u64())
        .unwrap_or(0);

    tracing::info!(amount = amount, has_token = token.is_some(), "Harvest complete");

    Ok(HarvestResult { token, amount })
}
