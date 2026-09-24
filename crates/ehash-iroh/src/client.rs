//! IrohClient wraps an iroh::Endpoint for outgoing connections.

use std::path::Path;

use anyhow::{Context, Result};
use iroh::endpoint::presets::{N0, N0DisableRelay};
use iroh::endpoint::Connection;
use iroh::{EndpointId, Endpoint};
use iroh_mdns_address_lookup::MdnsAddressLookupBuilder;

use crate::alpn::ALPN_EHASH_RPC_V1;

/// Client-side Iroh endpoint for connecting to ehash daemons.
pub struct IrohClient {
    endpoint: Endpoint,
}

impl IrohClient {
    /// Create a new client with an ephemeral identity and full N0 discovery (includes relay).
    pub async fn new() -> Result<Self> {
        let endpoint = Endpoint::builder(N0)
            .address_lookup(MdnsAddressLookupBuilder::default().advertise(false))
            .bind()
            .await
            .context("binding client iroh endpoint")?;
        Ok(Self { endpoint })
    }

    /// Create a client optimized for direct LAN connections (no relay traffic).
    /// Use when a direct address hint is available and relay is unnecessary.
    pub async fn new_direct() -> Result<Self> {
        let endpoint = Endpoint::builder(N0DisableRelay)
            .address_lookup(MdnsAddressLookupBuilder::default().advertise(false))
            .bind()
            .await
            .context("binding direct client iroh endpoint")?;
        Ok(Self { endpoint })
    }

    /// Create a client with a persistent identity and mDNS discovery.
    ///
    /// The key is stored at `<config_dir>/iroh.key`. If no key exists,
    /// a new one is generated and persisted. Subsequent calls with the
    /// same `config_dir` will reuse the same NodeId.
    pub async fn new_persistent(config_dir: &Path) -> Result<Self> {
        let key = crate::identity::load_or_generate_key(config_dir)?;
        let endpoint = Endpoint::builder(N0DisableRelay)
            .secret_key(key)
            .address_lookup(MdnsAddressLookupBuilder::default().advertise(false))
            .bind()
            .await
            .context("binding client iroh endpoint with persistent key")?;
        Ok(Self { endpoint })
    }

    /// Create a client with a persistent identity and full N0 discovery
    /// (includes relay), for peers that are not on the local network.
    ///
    /// Uses the same `<config_dir>/iroh.key` as [`Self::new_persistent`].
    pub async fn new_persistent_with_relay(config_dir: &Path) -> Result<Self> {
        let key = crate::identity::load_or_generate_key(config_dir)?;
        let endpoint = Endpoint::builder(N0)
            .secret_key(key)
            .address_lookup(MdnsAddressLookupBuilder::default().advertise(false))
            .bind()
            .await
            .context("binding relay-enabled client iroh endpoint with persistent key")?;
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

    /// Connect using a full EndpointAddr (with optional direct address hints).
    pub async fn connect_addr(&self, addr: iroh::EndpointAddr) -> Result<Connection> {
        let conn = self
            .endpoint
            .connect(addr, ALPN_EHASH_RPC_V1)
            .await
            .context("connecting with address hints")?;
        Ok(conn)
    }

    /// Get a reference to the underlying iroh Endpoint.
    pub fn inner(&self) -> &Endpoint {
        &self.endpoint
    }
}
