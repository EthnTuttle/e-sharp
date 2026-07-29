---
title: "LDK Server — Tor configuration (official [tor] proxy_address)"
source: "https://github.com/lightningdevkit/ldk-server/blob/main/docs/tor.md"
type: articles
ingested: 2026-07-29
tags: [ldk, ldk-server, tor, socks5, onion, proxy, outbound, hidden-service]
summary: "The LDK team's own ldk-server documents the canonical pattern: a single [tor] proxy_address SOCKS5 key that routes only OnionV3 peers through the proxy (clearnet dials direct), plus external Tor hidden service for inbound. This is the design template for adding SOCKS5 outbound dialing to ldk-node."
credibility: high
---

# LDK Server — Tor configuration

Official docs from the LDK team's server product — the closest thing to a supported reference implementation for Tor with an LDK node.

## Key findings

- `[tor]` config section has a single key: **`proxy_address`** (e.g. `127.0.0.1:9050`) — a SOCKS5 proxy for **outbound** connections.
- **Only OnionV3 peers are routed through the proxy.** IPv4/IPv6 peers, and chain-source endpoints (Electrum/Esplora) are **not** proxied — a privacy leak unless you also run a local bitcoind.
- **Inbound = external Tor daemon only.** The admin edits `torrc` with `HiddenServiceDir`/`HiddenServicePort`, then advertises the resulting `.onion` via `announcement_addresses`. ldk-server does not embed or manage Tor and does not create hidden services itself.
- The recommended split: SOCKS5 client for outbound onion dialing + external Tor hidden service for inbound reachability. Only Tor v3 is supported.

## Relevance to e#

This is the authoritative shape to mirror for the `cdk-ldk-node`/`ldk-node` SOCKS5 patch: one proxy-address config key, onion-only routing, outbound-dial-only scope. Makes the patch upstreamable against ldk-node issue #178.
