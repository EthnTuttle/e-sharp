use crate::error::Error;
use crate::types::{MiningStatus, MiningStatusResult, PairAck};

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

    /// Query current mining status from the daemon using JSON-newline RPC.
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

        let (mut send, recv) = conn
            .open_bi()
            .await
            .map_err(|e| Error::Daemon(format!("Failed to open bi stream: {e}")))?;

        // Build JSON-newline RPC request
        let request = serde_json::json!({
            "method": "get_mining_status",
            "params": null,
        });
        let mut bytes = serde_json::to_vec(&request)
            .map_err(|e| Error::Serialization(e.to_string()))?;
        bytes.push(b'\n');

        send.write_all(&bytes)
            .await
            .map_err(|e| Error::Daemon(format!("Failed to send status request: {e}")))?;
        send.finish()
            .map_err(|e| Error::Daemon(format!("Failed to finish send: {e}")))?;

        // Read JSON-newline response
        let mut reader = BufReader::new(recv);
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .await
            .map_err(|e| Error::Daemon(format!("Failed to read status response: {e}")))?;

        if line.is_empty() {
            return Err(Error::Daemon("Empty response from forge".to_string()));
        }

        let response: serde_json::Value = serde_json::from_str(line.trim())?;

        if let Some(err) = response.get("error") {
            return Err(Error::Daemon(format!("Mining status error: {}", err)));
        }

        let result = response
            .get("result")
            .ok_or_else(|| Error::Daemon("Missing 'result' in mining status response".to_string()))?;

        let status: MiningStatus = serde_json::from_value(result.clone())
            .map_err(|e| Error::Daemon(format!("Failed to parse mining status: {e}")))?;

        Ok(status)
    }

    /// Disconnect from the daemon and release the IrohClient.
    pub fn disconnect(&mut self) {
        tracing::info!(node_id = %self.node_id, "Disconnecting from daemon");
        self.client = None;
        self.connected = false;
    }
}

// --- UniFFI exported free functions ---

/// Result of pairing with a forge.
#[derive(Debug, Clone, uniffi::Record)]
pub struct PairResult {
    pub node_id: String,
    pub daemon_name: String,
    pub mint_node_id: Option<String>,
}

/// Pair with a forge using a one-time pair token.
///
/// Sends a JSON-newline `pair` RPC to the forge's pair service.
/// Returns the forge's node_id, daemon_name, and mint_node_id.
#[uniffi::export]
pub fn pair_with_forge(
    forge_node_id: String,
    pair_token: String,
    hpub: String,
) -> Result<PairResult, Error> {
    crate::android_init::runtime().block_on(pair_with_forge_inner(forge_node_id, pair_token, hpub))
}

async fn pair_with_forge_inner(
    forge_node_id: String,
    pair_token: String,
    hpub: String,
) -> Result<PairResult, Error> {
    let iroh_dir = crate::android_init::data_dir().join("iroh-client");
    let client = IrohClient::new_persistent(&iroh_dir)
        .await
        .map_err(|e| Error::Connection(format!("v1=Failed to create IrohClient: {e}")))?;

    let endpoint_id: EndpointId = forge_node_id
        .parse()
        .map_err(|e| Error::Connection(format!("v2=Invalid forge node_id: {e}")))?;

    let conn = client
        .connect(endpoint_id)
        .await
        .map_err(|e| Error::Pairing(format!("v3=Failed to connect to forge: {e}")))?;

    let (mut send, recv) = conn
        .open_bi()
        .await
        .map_err(|e| Error::Pairing(format!("v4=Failed to open bidi stream: {e}")))?;

    let request = serde_json::json!({
        "method": "pair",
        "params": {
            "pair_token": pair_token,
            "client_node_id": client.id().to_string(),
            "hpub": hpub,
        }
    });
    let mut bytes = serde_json::to_vec(&request)
        .map_err(|e| Error::Serialization(e.to_string()))?;
    bytes.push(b'\n');

    send.write_all(&bytes)
        .await
        .map_err(|e| Error::Pairing(format!("v5=Failed to send pair request: {e}")))?;
    send.finish()
        .map_err(|e| Error::Pairing(format!("v6=Failed to finish send: {e}")))?;

    let mut reader = tokio::io::BufReader::new(recv);
    let mut line = String::new();
    tokio::io::AsyncBufReadExt::read_line(&mut reader, &mut line)
        .await
        .map_err(|e| Error::Pairing(format!("v7=Failed to read pair response: {e}")))?;

    let response: serde_json::Value = serde_json::from_str(line.trim())
        .map_err(|e| Error::Pairing(format!("Invalid response JSON: {e}")))?;

    if let Some(err) = response.get("error") {
        return Err(Error::Pairing(format!("Forge rejected pairing: {}", err)));
    }

    let node_id = response["node_id"].as_str().unwrap_or("").to_string();
    let daemon_name = response["daemon_name"].as_str().unwrap_or("forge").to_string();
    let mint_node_id = response["mint_node_id"].as_str().map(|s| s.to_string());

    Ok(PairResult { node_id, daemon_name, mint_node_id })
}

/// Harvest available tokens from the forge.
///
/// Connects to the forge's pair service using JSON-newline RPC and sends
/// a `harvest` request. The forge returns a cashuB token if tokens are available.
#[uniffi::export]
pub fn harvest_from_forge(forge_node_id: String) -> Result<HarvestResult, Error> {
    crate::android_init::runtime().block_on(harvest_from_forge_inner(forge_node_id))
}

async fn harvest_from_forge_inner(forge_node_id: String) -> Result<HarvestResult, Error> {
    tracing::info!(forge = %forge_node_id, "Harvesting tokens from forge");

    let iroh_dir = crate::android_init::data_dir().join("iroh-client");
    let client = IrohClient::new_persistent(&iroh_dir)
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

/// Get the current mining status from the forge.
///
/// Connects to the forge's pair service using JSON-newline RPC and sends
/// a `get_mining_status` request. Returns real mining statistics.
#[uniffi::export]
pub fn get_mining_status(forge_node_id: String) -> Result<MiningStatusResult, Error> {
    crate::android_init::runtime().block_on(get_mining_status_inner(forge_node_id))
}

async fn get_mining_status_inner(forge_node_id: String) -> Result<MiningStatusResult, Error> {
    tracing::info!(forge = %forge_node_id, "Requesting mining status from forge");

    let iroh_dir = crate::android_init::data_dir().join("iroh-client");
    let client = IrohClient::new_persistent(&iroh_dir)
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

    // Build JSON-newline RPC request
    let request = serde_json::json!({
        "method": "get_mining_status",
        "params": null,
    });
    let mut bytes = serde_json::to_vec(&request)
        .map_err(|e| Error::Serialization(e.to_string()))?;
    bytes.push(b'\n');

    send.write_all(&bytes)
        .await
        .map_err(|e| Error::Daemon(format!("Failed to send status request: {e}")))?;
    send.finish()
        .map_err(|e| Error::Daemon(format!("Failed to finish send: {e}")))?;

    // Read JSON-newline response
    let mut reader = BufReader::new(recv);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .await
        .map_err(|e| Error::Daemon(format!("Failed to read status response: {e}")))?;

    if line.is_empty() {
        return Err(Error::Daemon("Empty response from forge".to_string()));
    }

    let response: serde_json::Value = serde_json::from_str(line.trim())?;

    if let Some(err) = response.get("error") {
        return Err(Error::Daemon(format!("Mining status error: {}", err)));
    }

    let result = response
        .get("result")
        .ok_or_else(|| Error::Daemon("Missing 'result' in mining status response".to_string()))?;

    let status: MiningStatus = serde_json::from_value(result.clone())
        .map_err(|e| Error::Daemon(format!("Failed to parse mining status: {e}")))?;

    tracing::info!(is_mining = status.is_mining, hashrate = status.hashrate, "Mining status received");

    Ok(MiningStatusResult::from(status))
}
