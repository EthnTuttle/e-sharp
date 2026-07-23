//! Effective data-plane endpoints for the metrics poller and wallet task.
//!
//! The supervisor is the single writer of an [`Endpoints`] snapshot, published
//! over a `tokio::sync::watch` channel. For a *local* service the endpoint is
//! the real localhost port; for a *remote* service it is the local end of an SSH
//! port-forward (only while that tunnel is active), and `None` when the tunnel is
//! down — so consumers show blank rather than a local daemon's data.

use std::path::PathBuf;

/// A snapshot of where each data-plane consumer should point right now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Endpoints {
    /// bitcoind JSON-RPC target (URL + auth), or `None` if unavailable.
    pub bitcoind: Option<BitcoindTarget>,
    /// JDC SV2 monitoring HTTP port on 127.0.0.1 (tunnel or local port).
    pub jdc_monitoring: Option<u16>,
    /// Translator SV2 monitoring HTTP port on 127.0.0.1.
    pub translator_monitoring: Option<u16>,
    /// Mint HTTP base URL (used to build the MintClient and poll the mint).
    pub mint_url: Option<String>,
    /// The mint's REAL HTTP port, for truthful display in NodeInfo fields
    /// (independent of the tunnel's local port).
    pub mint_http_display_port: Option<u16>,
    /// LDK web port on 127.0.0.1 (tunnel or local port) for Lightning calls.
    pub ldk_web_port: Option<u16>,
    /// SV2 authority public key parsed from the JDC config (display only).
    pub jdc_authority_pubkey: Option<String>,
}

/// A bitcoind JSON-RPC endpoint and how to authenticate to it.
#[derive(Debug, Clone, PartialEq)]
pub struct BitcoindTarget {
    pub url: String,
    pub cookie: CookieSource,
}

/// Where the bitcoind RPC cookie comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum CookieSource {
    /// Read `user:pass` from a local cookie file (local bitcoind).
    LocalPath(PathBuf),
    /// A `user:pass` string already fetched (e.g. from the remote host over SSH).
    /// An empty string means "no auth".
    Inline(String),
}
