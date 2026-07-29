---
title: "tokio-socks Socks5Stream + lightning-net-tokio setup_outbound seam"
source: "https://docs.rs/tokio-socks/latest/tokio_socks/tcp/socks5/struct.Socks5Stream.html"
type: articles
ingested: 2026-07-29
tags: [rust, tokio-socks, lightning-net-tokio, socks5, onion, setup_outbound, remote-resolution]
summary: "tokio-socks 0.5 Socks5Stream::connect(proxy, target) sends the target as TargetAddr::Domain for REMOTE (proxy-side) resolution of the .onion; .into_inner() yields a tokio TcpStream. lightning-net-tokio's public setup_outbound takes an already-connected std::net::TcpStream — the seam for injecting a SOCKS-dialed stream into LDK's PeerManager."
credibility: high
---

# tokio-socks + lightning-net-tokio seam

The two public APIs that make external SOCKS5 dialing into an LDK peer connection possible.

## tokio-socks (0.5.3)

- `Socks5Stream::connect<P: ToProxyAddrs, T: IntoTargetAddr>(proxy, target) -> Result<Socks5Stream<TcpStream>>`. The `tokio` feature (default-on) gates this.
- Pass the onion as a **string / `(host, port)` tuple** so it becomes `TargetAddr::Domain` — sent to the proxy with SOCKS5 ATYP `0x03` for **remote** resolution. **Never** pass a pre-resolved `SocketAddr` (a `.onion` has no A record; local resolution fails and leaks).
- `.into_inner()` recovers the underlying tokio `TcpStream`.
- **No built-in connect timeout** — wrap in `tokio::time::timeout`. Domain names capped at 255 bytes (a 62-char `.onion` fits).

## lightning-net-tokio (0.2.0)

- `pub fn setup_outbound<PM>(peer_manager: PM, their_node_id: PublicKey, stream: StdTcpStream) -> impl Future` — takes an **already-connected `std::net::TcpStream`**, synchronous, spawns its own processing internally (returned future needn't be driven).
- `connect_outbound` is just `TcpStream::connect(addr) [10s timeout] -> into_std() -> setup_outbound`. Replicate it but source the stream from SOCKS5.
- `PM::Target: APeerManager<Descriptor = SocketDescriptor>` — ldk-node's `Arc<PeerManager>` satisfies this.

## Relevance to e#

Dial the onion via `Socks5Stream::connect` (wrapped in a Tor-sized timeout), `.into_inner().into_std()`, then hand to `setup_outbound` — done inside ldk-node's `do_connect_peer` so it runs on the node's own runtime.
