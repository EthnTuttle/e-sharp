//! IrohClient wraps an iroh::Endpoint for outgoing connections.

use anyhow::{Context, Result};
use iroh::endpoint::presets::N0;
use iroh::endpoint::Connection;
use iroh::{EndpointId, Endpoint};

use crate::alpn::ALPN_EHASH_RPC_V1;

/// Client-side Iroh endpoint for connecting to ehash daemons.
pub struct IrohClient {
    endpoint: Endpoint,
}

impl IrohClient {
    /// Create a new client with an ephemeral identity.
    pub async fn new() -> Result<Self> {
        let endpoint = Endpoint::builder(N0)
            .bind()
            .await
            .context("binding client iroh endpoint")?;
        Ok(Self { endpoint })
    }

    /// Get this client's EndpointId (public key / node identity).
    pub fn id(&self) -> EndpointId {
        self.endpoint.id()
    }

    /// Connect to a remote daemon by EndpointId using the RPC ALPN.
    pub async fn connect(&self, endpoint_id: EndpointId) -> Result<Connection> {
        let conn = self
            .endpoint
            .connect(endpoint_id, ALPN_EHASH_RPC_V1)
            .await
            .with_context(|| format!("connecting to {}", endpoint_id))?;
        Ok(conn)
    }

    /// Get a reference to the underlying iroh Endpoint.
    pub fn inner(&self) -> &Endpoint {
        &self.endpoint
    }
}
