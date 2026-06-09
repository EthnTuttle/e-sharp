use crate::error::Error;
use crate::types::{MeltRequest, MeltResult, MiningStatus, PairAck, TokenBalance};

use ehash_iroh::IrohClient;
use iroh::EndpointId;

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

    /// Query token balance from the daemon.
    pub async fn get_tokens(&self) -> Result<TokenBalance, Error> {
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

        tracing::info!(target = %endpoint_id, "Requesting token balance from daemon");

        let conn = client
            .connect(endpoint_id)
            .await
            .map_err(|e| Error::Daemon(format!("Failed to connect for tokens: {e}")))?;

        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|e| Error::Daemon(format!("Failed to open bi stream: {e}")))?;

        send.write_all(b"get_tokens")
            .await
            .map_err(|e| Error::Daemon(format!("Failed to send token request: {e}")))?;

        send.finish()
            .map_err(|e| Error::Daemon(format!("Failed to finish send: {e}")))?;

        let response_bytes = recv
            .read_to_end(64 * 1024)
            .await
            .map_err(|e| Error::Daemon(format!("Failed to read token response: {e}")))?;

        let iroh_balance: ehash_iroh::TokenBalance = serde_json::from_slice(&response_bytes)
            .map_err(|e| Error::Daemon(format!("Failed to deserialize token balance: {e}")))?;

        Ok(TokenBalance::from(iroh_balance))
    }

    /// Request a melt (redeem ehash tokens for sats via Lightning).
    pub async fn melt(&self, request: MeltRequest) -> Result<MeltResult, Error> {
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
            target = %endpoint_id,
            amount = request.ehash_amount,
            "Sending melt request to daemon"
        );

        let conn = client
            .connect(endpoint_id)
            .await
            .map_err(|e| Error::Daemon(format!("Failed to connect for melt: {e}")))?;

        // Convert to ehash-iroh MeltQuoteRequest for the wire format.
        let iroh_request = ehash_iroh::MeltQuoteRequest {
            keyset_id: request.keyset_id.unwrap_or_default(),
            amount: request.ehash_amount,
            bolt11: request.bolt11.unwrap_or_default(),
        };

        let request_bytes = serde_json::to_vec(&iroh_request)
            .map_err(|e| Error::Daemon(format!("Failed to serialize melt request: {e}")))?;

        let (mut send, mut recv) = conn
            .open_bi()
            .await
            .map_err(|e| Error::Daemon(format!("Failed to open bi stream: {e}")))?;

        send.write_all(&request_bytes)
            .await
            .map_err(|e| Error::Daemon(format!("Failed to send melt request: {e}")))?;

        send.finish()
            .map_err(|e| Error::Daemon(format!("Failed to finish send: {e}")))?;

        let response_bytes = recv
            .read_to_end(64 * 1024)
            .await
            .map_err(|e| Error::Daemon(format!("Failed to read melt response: {e}")))?;

        let iroh_result: ehash_iroh::MeltResult = serde_json::from_slice(&response_bytes)
            .map_err(|e| Error::Daemon(format!("Failed to deserialize melt result: {e}")))?;

        Ok(MeltResult::from(iroh_result))
    }

    /// Disconnect from the daemon and release the IrohClient.
    pub fn disconnect(&mut self) {
        tracing::info!(node_id = %self.node_id, "Disconnecting from daemon");
        self.client = None;
        self.connected = false;
    }
}
