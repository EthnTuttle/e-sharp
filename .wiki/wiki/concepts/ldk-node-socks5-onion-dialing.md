---
title: "LDK-node SOCKS5 / Tor Onion Dialing"
category: concept
sources:
  - raw/articles/2026-07-29-ldk-server-tor-config.md
  - raw/articles/2026-07-29-ldk-node-tor-issues-178-834.md
  - raw/articles/2026-07-29-tokio-socks-and-net-tokio-seam.md
  - raw/articles/2026-07-29-bolt7-onion-addr-socks5-rfc1928.md
created: 2026-07-29
updated: 2026-07-29
tags: [ldk-node, tor, socks5, onion, proxy, setup_outbound, tokio-socks, connection]
aliases: [ldk-node tor, ldk socks5, onion peer dialing, cdk-ldk-node tor]
confidence: high
volatility: warm
verified: 2026-07-29
summary: "ldk-node 0.7 cannot dial .onion peers: its to_socket_addrs() rejects OnionV3 before any socket opens, and there is no SOCKS/proxy support upstream (issue #178). The fix is a vendored fork adding socks_proxy to Config and, in ConnectionManager::do_connect_peer, an onion branch that dials via tokio-socks Socks5Stream (remote resolution, Tor-sized timeout) then hands the connected std TcpStream to lightning-net-tokio::setup_outbound. Mirror ldk-server's [tor] proxy_address design: onion-only routing, outbound-dial only."
---

# LDK-node SOCKS5 / Tor Onion Dialing

How to make an [[ldk-channel-state-persistence|ldk-node]]-based mint dial Tor-only (`.onion`) Lightning peers — and why it requires patching ldk-node itself.

## Why it doesn't work out of the box

- `SocketAddress::from_str` *parses* onion v3 fine, but at **dial time** ldk-node's `ConnectionManager::do_connect_peer` calls `addr.to_socket_addrs()`, whose impl explicitly errors on `OnionV3` ("Resolution of OnionV3 addresses is currently unsupported"). The connection fails before any socket opens.
- Upstream ldk-node has **no SOCKS/proxy support** — tracked as open issue **#178** since Oct 2023. (Issue #834's `TorConfig` is a *reporter's fork*, not upstream.)
- The dial happens *inside* ldk-node, needing its `Arc<PeerManager>`, which is **private** (`pub(crate)` type alias, no public accessor). So the patch cannot live in `cdk-ldk-node` — ldk-node must be vendored and patched.

## The seam

`lightning-net-tokio::setup_outbound(peer_manager, node_id, std_stream)` is **public** and takes an already-connected `std::net::TcpStream`. `connect_outbound` is just `TcpStream::connect(addr) [10s timeout] → into_std() → setup_outbound`. Replicate it, but source the stream from a SOCKS5 dial:

1. Onion branch (only when `socks_proxy` is `Some` **and** addr is `OnionV3`): render `SocketAddress` Display → `<56char>.onion:<port>`.
2. `tokio_socks::Socks5Stream::connect(proxy, target)` with the target as a **`TargetAddr::Domain`** (string), so Tor resolves it remotely (SOCKS5 ATYP 0x03). Never a pre-resolved `SocketAddr`.
3. Wrap in `tokio::time::timeout` (~60s — Tor circuit builds are slow; `setup_outbound` has no timeout of its own).
4. `.into_inner().into_std()?` → `setup_outbound(Arc::clone(&peer_manager), node_id, std_stream)` → drive the existing post-connect wait loop.
5. Clearnet (IPv4/IPv6/Hostname) falls through to the unchanged `to_socket_addrs()` + `connect_outbound` path.

`do_connect_peer` is the **single** outbound funnel, so patching it also covers the background reconnect loop and `ConnectionNeeded` events.

## Critical correctness points

- **Patch before `to_socket_addrs()`**, not just the dial call — else onion errors out before reaching the branch (no-op patch).
- **Propagate `ConnectionFailed` on every error branch** (timeout, SOCKS error, `into_std` failure); no `.unwrap()`. A pending-connection subscriber entry is already inserted, so an un-propagated `Err` hangs every waiter forever.
- **Onion-only gate** (`OnionV3`, not `Hostname`) — routing DNS hostnames through the proxy would silently tunnel clearnet peers over Tor.
- **Fail-fast validation:** if any configured peer/listen/announce address is `OnionV3` and `socks_proxy` is `None`, error at build — else persisted onion peers silently never reconnect.
- **Outbound-dial only:** an onion `listening_address` crashes `Node::start()` (its `to_socket_addrs()` also rejects onion). Inbound-over-Tor needs an external hidden service — out of scope.

## Design template

Mirror the LDK team's own **ldk-server** `[tor] proxy_address` design: one SOCKS5 proxy key, **only OnionV3 peers routed** through it, inbound left to an external Tor hidden service. This shape is upstreamable against ldk-node #178.

## See Also

- [[lightning-over-tor]] — reliability/latency/privacy tradeoffs and why hybrid beats pure-Tor
- [[ldk-channel-state-persistence]] — the fund-safety layer of the same node
- [[fork-management-strategy]] — vendoring/patch mechanics for `forks/ldk-node`
