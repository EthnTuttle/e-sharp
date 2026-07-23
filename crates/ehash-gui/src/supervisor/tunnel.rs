//! SSH local port-forward manager for the remote data plane.
//!
//! For each remote service that exposes an HTTP/RPC data-plane endpoint, we open
//! an SSH `-L` forward (`ForwardType::Local`) binding a fixed local port that
//! relays through the shared mux `Session` to the daemon's real port on the
//! remote host's loopback. Consumers (metrics poller, wallet task) then hit
//! `127.0.0.1:{local}` exactly as if the daemon were local.
//!
//! Local ports follow `local = remote + 10000` so they are mnemonic and clear of
//! the operator's own local daemons. The forwards' lifetime is bound to the mux
//! `Session`: when the session drops, the master exits and the kernel frees the
//! listeners, so [`TunnelManager::forget_all`] simply clears bookkeeping.

use std::collections::HashSet;
use std::net::Ipv4Addr;

use openssh::{ForwardType, Session};

use crate::persistence::config::AppConfig;
use crate::types::ServiceId;

// Fixed local listen ports (remote real port + 10000).
pub const LOCAL_BITCOIND: u16 = 18332;
pub const LOCAL_MINT: u16 = 18092;
pub const LOCAL_LDK: u16 = 18094;
pub const LOCAL_JDC: u16 = 18081;
pub const LOCAL_TRANS: u16 = 18080;

/// Identifies a single forwarded data-plane endpoint.
#[derive(Debug, Hash, Eq, PartialEq, Clone, Copy)]
pub enum TunnelKey {
    Bitcoind,
    Mint,
    /// The cdk-ldk-node admin web server (loopback-only on the remote) that
    /// serves the /api/* Lightning-management endpoints.
    Ldk,
    JdcMon,
    TransMon,
}

/// One desired forward: `(key, local_listen_port, remote_connect_port)`.
type ForwardSpec = (TunnelKey, u16, u16);

/// Which forwards a config wants, given which services are enabled + remote.
pub fn forwards_for(cfg: &AppConfig) -> Vec<ForwardSpec> {
    let mut out = Vec::new();
    let rp = &cfg.remote_ports;

    let want = |svc| cfg.is_enabled(svc) && cfg.is_remote(svc);

    if want(ServiceId::Bitcoind) {
        out.push((TunnelKey::Bitcoind, LOCAL_BITCOIND, rp.bitcoind_rpc));
    }
    if want(ServiceId::EhashMint) {
        // Two forwards: the mint's public Cashu HTTP API (metrics/wallet) and the
        // cdk-ldk-node admin web server (Lightning /api/*), both served by the
        // mint process but on separate ports.
        out.push((TunnelKey::Mint, LOCAL_MINT, rp.mint_http));
        out.push((TunnelKey::Ldk, LOCAL_LDK, rp.mint_ldk_web));
    }
    if want(ServiceId::Jdc) {
        out.push((TunnelKey::JdcMon, LOCAL_JDC, rp.jdc_monitoring));
    }
    if want(ServiceId::Translator) {
        out.push((TunnelKey::TransMon, LOCAL_TRANS, rp.translator_monitoring));
    }
    out
}

/// The `(local, remote)` port pair for a key under a given config, if that key
/// is wanted there. Used to `close_port_forward` with the exact original triple.
pub fn ports_for(cfg: &AppConfig, key: TunnelKey) -> Option<(u16, u16)> {
    forwards_for(cfg)
        .into_iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, local, remote)| (local, remote))
}

/// Keys whose forward must be torn down when moving from `old` to `new`: either
/// no longer wanted, OR wanted with a *different* `(local, remote)` port pair
/// (a port-value edit). Returns each with its OLD triple so the caller can
/// `close_port_forward` with the exact args it was opened with, then re-establish.
pub fn keys_to_reclose(old: &AppConfig, new: &AppConfig) -> Vec<(TunnelKey, u16, u16)> {
    forwards_for(old)
        .into_iter()
        .filter(|(k, local, remote)| ports_for(new, *k) != Some((*local, *remote)))
        .collect()
}

/// Tracks which forwards are currently bound on the live mux session.
#[derive(Default)]
pub struct TunnelManager {
    active: HashSet<TunnelKey>,
}

impl TunnelManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// True if the given forward is currently bound (so its endpoint is usable).
    pub fn is_active(&self, key: TunnelKey) -> bool {
        self.active.contains(&key)
    }

    /// Establish every wanted forward not already active on this session.
    /// Best-effort per forward: a bind failure leaves that key inactive (its
    /// endpoint stays `None`) and is retried on the next connect.
    pub async fn establish_all(&mut self, session: &Session, cfg: &AppConfig) {
        for (key, local, remote) in forwards_for(cfg) {
            if self.active.contains(&key) {
                continue;
            }
            let res = tokio::time::timeout(
                std::time::Duration::from_secs(8),
                session.request_port_forward(
                    ForwardType::Local,
                    (Ipv4Addr::LOCALHOST, local),
                    (Ipv4Addr::LOCALHOST, remote),
                ),
            )
            .await;
            match res {
                Ok(Ok(())) => {
                    tracing::info!(
                        "SSH tunnel established: 127.0.0.1:{} -> remote:{}",
                        local,
                        remote
                    );
                    self.active.insert(key);
                }
                Ok(Err(e)) => {
                    tracing::warn!(
                        "SSH tunnel failed: 127.0.0.1:{} -> remote:{}: {} (will retry)",
                        local,
                        remote,
                        e
                    );
                }
                Err(_) => {
                    tracing::warn!(
                        "SSH tunnel timed out: 127.0.0.1:{} -> remote:{} (will retry)",
                        local,
                        remote
                    );
                }
            }
        }
    }

    /// Close a single forward on a still-live session (same-host remote→local
    /// toggle). Best-effort; the identical arg triple is required by openssh.
    pub async fn close(&mut self, session: &Session, key: TunnelKey, local: u16, remote: u16) {
        if !self.active.remove(&key) {
            return;
        }
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(8),
            session.close_port_forward(
                ForwardType::Local,
                (Ipv4Addr::LOCALHOST, local),
                (Ipv4Addr::LOCALHOST, remote),
            ),
        )
        .await;
        tracing::info!("SSH tunnel closed: 127.0.0.1:{} -> remote:{}", local, remote);
    }

    /// Drop all bookkeeping. Used when the mux session is being torn down — the
    /// forwards die with the master, so no explicit close is needed.
    pub fn forget_all(&mut self) {
        self.active.clear();
    }
}
