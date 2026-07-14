//! IrohEndpoint wraps an iroh::Endpoint with admission logic.

use std::path::Path;

use anyhow::{Context, Result};
use iroh::endpoint::presets::N0;
use iroh::Endpoint;
use iroh_mdns_address_lookup::MdnsAddressLookupBuilder;

use crate::admission::AdmissionPolicy;
use crate::alpn::{ALPN_EHASH_RPC_V1, ALPN_EHASH_SV2_V1};
use crate::config::IrohConfig;
use crate::identity::load_or_generate_key;

/// Server-side Iroh endpoint that wraps admission policy.
pub struct IrohEndpoint {
    /// The underlying iroh endpoint.
    endpoint: Endpoint,
    /// The node ID string for this endpoint.
    node_id_str: String,
    /// Admission policy for incoming connections.
    pub admission: AdmissionPolicy,
}

impl IrohEndpoint {
    /// Bind a new Iroh endpoint with the given configuration.
    ///
    /// Loads or generates a persistent identity key from `config_dir`,
    /// configures ALPN protocols, and sets up discovery.
    pub async fn bind(config_dir: &Path, _config: &IrohConfig) -> Result<Self> {
        let key = load_or_generate_key(config_dir)?;
        let node_id_str = key.public().to_string();

        let endpoint = Endpoint::builder(N0)
            .secret_key(key)
            .alpns(vec![
                ALPN_EHASH_RPC_V1.to_vec(),
                ALPN_EHASH_SV2_V1.to_vec(),
            ])
            .address_lookup(MdnsAddressLookupBuilder::default())
            .bind()
            .await
            .context("binding iroh endpoint")?;

        let admission = AdmissionPolicy::load(config_dir)
            .unwrap_or_else(|_| {
                AdmissionPolicy::new(
                    crate::admission::AdmissionMode::PairThenAllowlist,
                    vec![],
                )
            });

        tracing::info!(node_id = %node_id_str, "Iroh endpoint bound");

        Ok(Self {
            endpoint,
            node_id_str,
            admission,
        })
    }

    /// Get the NodeId string for this endpoint.
    pub fn node_id(&self) -> &str {
        &self.node_id_str
    }

    /// Get a reference to the underlying iroh Endpoint.
    ///
    /// Use this to wire up custom accept loops in each daemon.
    pub fn inner(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Consume self and return the inner Endpoint and AdmissionPolicy.
    ///
    /// This is useful for daemons that need to run their own accept loop.
    pub fn into_parts(self) -> (Endpoint, AdmissionPolicy) {
        (self.endpoint, self.admission)
    }
}
