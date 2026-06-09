//! Iroh P2P transport — connects to ehash daemons via the Iroh overlay network.
//!
//! All code is gated behind `#[cfg(feature = "iroh")]` and uses the `ehash-iroh`
//! crate for endpoint management and RPC types.

use anyhow::{anyhow, Context, Result};
use tracing::{debug, info};

use ehash_iroh::client::IrohClient;
use ehash_iroh::types::{MiningStatus, PairAck, TokenBalance};
use ehash_iroh::EndpointId;

/// Iroh-based P2P transport for connecting to remote ehash daemons.
pub struct IrohTransport {
    client: IrohClient,
    remote_id: Option<EndpointId>,
}

impl IrohTransport {
    /// Create a new IrohTransport with an ephemeral client identity.
    pub async fn new() -> Result<Self> {
        let client = IrohClient::new()
            .await
            .context("creating iroh client endpoint")?;
        info!("Iroh transport initialized, local id: {}", client.id());
        Ok(Self {
            client,
            remote_id: None,
        })
    }

    /// Connect to a remote daemon by its EndpointId (base32 or hex string).
    pub async fn connect(&mut self, node_id: &str) -> Result<()> {
        let endpoint_id: EndpointId = node_id
            .parse()
            .with_context(|| format!("parsing node_id: {}", node_id))?;

        // Verify we can establish a connection
        let _conn = self
            .client
            .connect(endpoint_id)
            .await
            .with_context(|| format!("connecting to remote daemon {}", node_id))?;

        info!("Connected to remote daemon: {}", node_id);
        self.remote_id = Some(endpoint_id);
        Ok(())
    }

    /// Returns true if a remote daemon has been connected.
    pub fn is_connected(&self) -> bool {
        self.remote_id.is_some()
    }

    /// Fetch the current mining status from the connected daemon.
    pub async fn get_mining_status(&self) -> Result<MiningStatus> {
        let _remote = self.require_connected()?;
        // TODO: implement RPC call over quic stream once protocol is defined
        Err(anyhow!(
            "get_mining_status not yet implemented — awaiting RPC protocol"
        ))
    }

    /// Fetch the aggregate token balance from the connected daemon.
    pub async fn get_balance(&self) -> Result<TokenBalance> {
        let _remote = self.require_connected()?;
        // TODO: implement RPC call over quic stream once protocol is defined
        Err(anyhow!(
            "get_balance not yet implemented — awaiting RPC protocol"
        ))
    }

    /// Pair this client with a daemon using a one-time pairing token.
    pub async fn pair(&self, token: &str) -> Result<PairAck> {
        let _remote = self.require_connected()?;
        debug!("Initiating pairing with token: {}...", &token[..8.min(token.len())]);
        // TODO: implement pairing handshake over quic stream
        Err(anyhow!(
            "pair not yet implemented — awaiting RPC protocol"
        ))
    }

    /// Check if the remote daemon is reachable and healthy.
    pub async fn health_check(&self) -> Result<bool> {
        let remote = self.require_connected()?;
        // Attempt a fresh connection as a liveness probe
        match self.client.connect(remote).await {
            Ok(_conn) => Ok(true),
            Err(e) => {
                debug!("Health check failed: {}", e);
                Ok(false)
            }
        }
    }

    /// Get the local client's EndpointId.
    pub fn local_id(&self) -> EndpointId {
        self.client.id()
    }

    /// Helper: return the remote EndpointId or error if not connected.
    fn require_connected(&self) -> Result<EndpointId> {
        self.remote_id
            .ok_or_else(|| anyhow!("not connected to any remote daemon"))
    }
}
