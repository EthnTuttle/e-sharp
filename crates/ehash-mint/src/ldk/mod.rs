//! LDK Lightning node integration for ehash-mint.
//!
//! This module provides Lightning Network functionality for melt payouts
//! using `cdk-ldk-node` as the backend.
//!
//! # Architecture
//!
//! The LDK node is embedded within ehash-mint and uses Bitcoin RPC as its
//! chain source (same as orphan detection). When miners melt ehash tokens,
//! this module handles paying their Lightning invoices.
//!
//! # BOLT12 Offers
//!
//! On startup, the mint creates a reusable BOLT12 offer that anyone can pay
//! to fund miner payouts. Any incoming BOLT12 payment triggers keyset rotation
//! and enables immediate melting at the calculated ehash:sat ratio.
//!
//! # Configuration
//!
//! LDK is optional and only enabled when `ldk.enabled = true` in config.
//! It requires `bitcoin_rpc` to also be configured for chain data.

use std::net::SocketAddr;
use std::sync::Arc;

use cdk_common::common::FeeReserve;
use cdk_ldk_node::{BitcoinRpcConfig as LdkBitcoinRpcConfig, ChainSource, CdkLdkNode, CdkLdkNodeBuilder, GossipSource};
use ldk_node::lightning::ln::msgs::SocketAddress;
use tokio::sync::RwLock;
use tracing::{info, warn};

use crate::bitcoin::BitcoinRpcConfig;
use crate::config::LdkConfig;
use crate::error::{Error, Result};

/// Parse network string to bitcoin Network.
fn parse_network(network: &str) -> Result<ldk_node::bitcoin::Network> {
    match network.to_lowercase().as_str() {
        "bitcoin" | "mainnet" => Ok(ldk_node::bitcoin::Network::Bitcoin),
        "testnet" => Ok(ldk_node::bitcoin::Network::Testnet),
        "signet" => Ok(ldk_node::bitcoin::Network::Signet),
        "regtest" => Ok(ldk_node::bitcoin::Network::Regtest),
        _ => Err(Error::InvalidConfig(format!("Unknown network: {}", network))),
    }
}

/// Parse socket address to LDK SocketAddress.
fn parse_listen_address(host: &str, port: u16) -> Result<SocketAddress> {
    let addr_str = format!("{}:{}", host, port);
    
    // Try to parse as IP:port first
    if let Ok(socket_addr) = addr_str.parse::<SocketAddr>() {
        match socket_addr {
            SocketAddr::V4(v4) => Ok(SocketAddress::TcpIpV4 {
                addr: v4.ip().octets(),
                port: v4.port(),
            }),
            SocketAddr::V6(v6) => Ok(SocketAddress::TcpIpV6 {
                addr: v6.ip().octets(),
                port: v6.port(),
            }),
        }
    } else {
        Err(Error::InvalidConfig(format!(
            "Invalid listen address: {}",
            addr_str
        )))
    }
}

/// Guard against a configured mnemonic silently replacing an existing node identity.
///
/// ldk-node initialised from a BIP39 mnemonic ignores any pre-existing `keys_seed`
/// file and derives the wallet from `mnemonic.to_seed("")` (64 bytes). If this node
/// was previously started *without* a mnemonic it already has a random `keys_seed`;
/// switching would orphan its on-chain funds and change its node id. We therefore
/// refuse to start when a `keys_seed` exists whose bytes don't match the mnemonic.
///
/// Returns `Ok(())` when there is no existing seed (fresh node) or when the existing
/// seed matches the mnemonic; returns an error on mismatch.
fn verify_mnemonic_matches_seed(
    mnemonic: &bip39::Mnemonic,
    keys_seed_path: &std::path::Path,
) -> Result<()> {
    if !keys_seed_path.exists() {
        return Ok(());
    }
    let existing = std::fs::read(keys_seed_path)?;
    let derived = mnemonic.to_seed("");
    if existing != derived {
        return Err(Error::Ldk(format!(
            "LDK mnemonic does not match the existing wallet seed at {}. Starting would \
             switch to a different node identity and orphan any funds. Remove \
             `[ldk].mnemonic` to keep the current node, or move `keys_seed` aside only if \
             you are intentionally migrating to a new node.",
            keys_seed_path.display()
        )));
    }
    info!("LDK mnemonic matches existing wallet seed");
    Ok(())
}

/// Create and configure a CdkLdkNode for melt payouts.
///
/// # Arguments
/// * `ldk_config` - LDK configuration from ehash-mint settings
/// * `bitcoin_rpc_config` - Bitcoin RPC configuration (required for chain source)
/// * `kv_store` - KV store cdk-ldk-node uses for BOLT12 quote bookkeeping
///   (the mint's own database, as upstream cdk-mintd does)
///
/// # Returns
/// A configured but not yet started `CdkLdkNode`.
pub fn create_ldk_node(
    ldk_config: &LdkConfig,
    bitcoin_rpc_config: &BitcoinRpcConfig,
    kv_store: cdk_common::database::DynKVStore,
) -> Result<CdkLdkNode> {
    let network = parse_network(&ldk_config.network)?;
    
    // Convert our BitcoinRpcConfig to LDK's format
    let (rpc_user, rpc_password) = bitcoin_rpc_config.auth_credentials();
    let chain_source = ChainSource::BitcoinRpc(LdkBitcoinRpcConfig {
        host: bitcoin_rpc_config.host.clone(),
        port: bitcoin_rpc_config.port,
        user: rpc_user,
        password: rpc_password,
    });
    
    // Use P2P gossip for network topology
    let gossip_source = GossipSource::P2P;
    
    // Parse listening address
    let listen_addr = parse_listen_address(&ldk_config.listen_host, ldk_config.listen_port)?;
    
    // Configure fee reserve
    let fee_reserve = FeeReserve {
        percent_fee_reserve: ldk_config.fee_percent,
        min_fee_reserve: ldk_config.min_fee.into(),
    };
    
    // Ensure storage directory exists
    let storage_path = ldk_config.storage_dir.to_string_lossy().to_string();
    if let Err(e) = std::fs::create_dir_all(&ldk_config.storage_dir) {
        warn!(
            path = %storage_path,
            error = %e,
            "Failed to create LDK storage directory"
        );
    }
    
    info!(
        network = %network,
        storage_dir = %storage_path,
        listen_addr = %format!("{}:{}", ldk_config.listen_host, ldk_config.listen_port),
        "Creating LDK node"
    );
    
    let mut builder = CdkLdkNodeBuilder::new(
        network,
        chain_source,
        gossip_source,
        storage_path,
        fee_reserve,
        vec![listen_addr],
        kv_store,
    );

    // If a BIP39 mnemonic is configured, derive the node seed from it so the
    // words are a complete backup of the on-chain wallet + node identity.
    //
    // Safety: ldk-node initialised from a mnemonic ignores any pre-existing
    // `keys_seed` file. If this node was previously started WITHOUT a mnemonic
    // it already has a random `keys_seed`; silently switching would orphan its
    // funds. Guard against that by refusing to start when a `keys_seed` exists
    // whose bytes don't match the mnemonic-derived seed.
    if let Some(ref phrase) = ldk_config.mnemonic {
        let mnemonic = bip39::Mnemonic::parse(phrase.trim())
            .map_err(|e| Error::InvalidConfig(format!("Invalid LDK mnemonic: {}", e)))?;

        verify_mnemonic_matches_seed(&mnemonic, &ldk_config.storage_dir.join("keys_seed"))?;

        builder = builder.with_seed(mnemonic);
        info!("LDK node seed sourced from configured BIP39 mnemonic");
    }

    // If a SOCKS5 proxy is configured, route outbound Tor (.onion) peer connections through it.
    if let Some(ref proxy) = ldk_config.socks_proxy {
        let proxy_addr: SocketAddr = proxy.parse().map_err(|e| {
            Error::InvalidConfig(format!("Invalid LDK socks_proxy address '{}': {}", proxy, e))
        })?;
        builder = builder.with_socks_proxy(proxy_addr);
        info!(proxy = %proxy_addr, "LDK Tor SOCKS5 proxy configured for onion peer dialing");
    }

    let mut node = builder.build()
        .map_err(|e| Error::Ldk(format!("Failed to create LDK node: {}", e)))?;
    
    // Configure web server if enabled
    if let Some(web_port) = ldk_config.web_port {
        let web_addr = SocketAddr::from(([127, 0, 0, 1], web_port));
        node.set_web_addr(Some(web_addr));
        info!(addr = %web_addr, "LDK web interface configured");
    }
    
    Ok(node)
}

/// Start an LDK node and return it wrapped in an Arc.
///
/// This starts the node's event loop and chain sync tasks.
pub async fn start_ldk_node(node: CdkLdkNode) -> Result<Arc<CdkLdkNode>> {
    use cdk_common::payment::MintPayment;
    
    node.start().await.map_err(|e| {
        Error::Ldk(format!("Failed to start LDK node: {}", e))
    })?;
    
    let node_arc = Arc::new(node);
    
    // Log node info
    let inner = node_arc.node();
    info!(
        node_id = %inner.node_id(),
        "LDK node started"
    );
    
    Ok(node_arc)
}

/// BOLT12 offer information for the mint.
///
/// Contains the reusable BOLT12 offer that anyone can pay to fund miner payouts.
#[derive(Debug, Clone)]
pub struct Bolt12OfferInfo {
    /// The BOLT12 offer string (lno1...)
    pub offer: String,
    /// The offer ID for tracking payments
    pub offer_id: String,
}

/// Shared state for BOLT12 functionality.
///
/// This is passed to the HTTP server to expose the offer endpoint.
#[derive(Debug, Clone)]
pub struct Bolt12State {
    inner: Arc<RwLock<Option<Bolt12OfferInfo>>>,
}

impl Bolt12State {
    /// Create a new empty BOLT12 state.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(None)),
        }
    }

    /// Set the BOLT12 offer info.
    pub async fn set_offer(&self, offer: Bolt12OfferInfo) {
        let mut guard = self.inner.write().await;
        *guard = Some(offer);
    }

    /// Get the BOLT12 offer string, if available.
    pub async fn get_offer(&self) -> Option<String> {
        let guard = self.inner.read().await;
        guard.as_ref().map(|info| info.offer.clone())
    }

    /// Get full offer info, if available.
    pub async fn get_offer_info(&self) -> Option<Bolt12OfferInfo> {
        let guard = self.inner.read().await;
        guard.clone()
    }
}

impl Default for Bolt12State {
    fn default() -> Self {
        Self::new()
    }
}

/// Create a reusable BOLT12 offer for funding miner payouts.
///
/// This creates a variable-amount offer that anyone can pay. The offer
/// is persisted across restarts (stored in LDK node data).
///
/// # Arguments
/// * `node` - The started LDK node
/// * `description` - Description for the offer (shown to payers)
///
/// # Returns
/// The offer string and offer ID
pub fn create_bolt12_offer(
    node: &CdkLdkNode,
    description: &str,
) -> Result<Bolt12OfferInfo> {
    let inner = node.node();
    
    // Create a variable-amount offer with no expiry (reusable forever)
    let offer = inner
        .bolt12_payment()
        .receive_variable_amount(description, None)
        .map_err(|e| Error::Ldk(format!("Failed to create BOLT12 offer: {}", e)))?;
    
    let offer_id = offer.id().to_string();
    let offer_str = offer.to_string();
    
    info!(
        offer_id = %offer_id,
        offer = %offer_str,
        "Created BOLT12 offer for miner payouts"
    );
    
    Ok(Bolt12OfferInfo {
        offer: offer_str,
        offer_id,
    })
}

/// Generate a fresh on-chain address from the LDK wallet and return its scriptPubKey.
///
/// Each call produces a new address, ensuring each JDC connection gets a unique
/// coinbase destination for privacy and tracking purposes.
pub fn get_coinbase_script(node: &CdkLdkNode) -> crate::error::Result<ldk_node::bitcoin::ScriptBuf> {
    let address = node
        .node()
        .onchain_payment()
        .new_address()
        .map_err(|e| Error::InvalidConfig(format!("LDK new_address failed: {:?}", e)))?;
    Ok(address.script_pubkey())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_network() {
        assert!(matches!(parse_network("regtest"), Ok(ldk_node::bitcoin::Network::Regtest)));
        assert!(matches!(parse_network("bitcoin"), Ok(ldk_node::bitcoin::Network::Bitcoin)));
        assert!(matches!(parse_network("testnet"), Ok(ldk_node::bitcoin::Network::Testnet)));
        assert!(matches!(parse_network("signet"), Ok(ldk_node::bitcoin::Network::Signet)));
        assert!(parse_network("invalid").is_err());
    }

    #[test]
    fn test_parse_listen_address() {
        let addr = parse_listen_address("127.0.0.1", 9735).unwrap();
        assert!(matches!(addr, SocketAddress::TcpIpV4 { port: 9735, .. }));
        
        let addr = parse_listen_address("0.0.0.0", 9736).unwrap();
        assert!(matches!(addr, SocketAddress::TcpIpV4 { port: 9736, .. }));
    }

    #[test]
    fn test_ldk_config_default() {
        let config = LdkConfig::default();
        assert!(config.enabled);
        assert_eq!(config.network, "regtest");
        assert_eq!(config.listen_port, 9735);
        assert!(config.mnemonic.is_none());
    }

    // A fixed valid 24-word test mnemonic (all "abandon ... art").
    const TEST_MNEMONIC: &str = "abandon abandon abandon abandon abandon abandon abandon abandon \
        abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon \
        abandon abandon abandon abandon abandon art";

    #[test]
    fn test_verify_seed_fresh_node_ok() {
        // No keys_seed file yet → always allowed.
        let mnemonic = bip39::Mnemonic::parse(TEST_MNEMONIC).unwrap();
        let missing = std::path::Path::new("/nonexistent/ehash-test/keys_seed");
        assert!(verify_mnemonic_matches_seed(&mnemonic, missing).is_ok());
    }

    #[test]
    fn test_verify_seed_matching_ok() {
        let mnemonic = bip39::Mnemonic::parse(TEST_MNEMONIC).unwrap();
        let dir = std::env::temp_dir().join("ehash-ldk-seed-match-test");
        std::fs::create_dir_all(&dir).unwrap();
        let seed_path = dir.join("keys_seed");
        // Write the exact seed ldk-node would derive from the mnemonic.
        std::fs::write(&seed_path, mnemonic.to_seed("")).unwrap();
        let result = verify_mnemonic_matches_seed(&mnemonic, &seed_path);
        std::fs::remove_dir_all(&dir).ok();
        assert!(result.is_ok(), "matching seed should be accepted");
    }

    #[test]
    fn test_verify_seed_mismatch_rejected() {
        let mnemonic = bip39::Mnemonic::parse(TEST_MNEMONIC).unwrap();
        let dir = std::env::temp_dir().join("ehash-ldk-seed-mismatch-test");
        std::fs::create_dir_all(&dir).unwrap();
        let seed_path = dir.join("keys_seed");
        // A different (random-looking) 64-byte seed — simulates a pre-existing node.
        std::fs::write(&seed_path, [0x11u8; 64]).unwrap();
        let result = verify_mnemonic_matches_seed(&mnemonic, &seed_path);
        std::fs::remove_dir_all(&dir).ok();
        assert!(result.is_err(), "mismatched seed must be rejected to protect funds");
    }
}
