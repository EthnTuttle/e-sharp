---
title: "Iroh P2P Networking for Remote Daemon Control"
source: https://docs.rs/iroh/latest/iroh/ + https://github.com/n0-computer/iroh + https://www.iroh.computer/blog/irpc + https://www.iroh.computer/blog/paycode
type: article
tags: [iroh, p2p, quic, nat-traversal, rpc, remote, rust]
ingested: 2026-06-02
quality: 5
summary: "Iroh (v1.0-rc.1) provides QUIC-based P2P connectivity with NAT traversal, mutual NodeId auth, and typed RPC via irpc -- ideal for connecting an egui controller to remote ehash daemons without port forwarding."
---

# Iroh P2P Networking for Remote Daemon Control

## Overview

Iroh (from n0/number0) is a Rust networking library that enables "dial keys instead of IP addresses" connectivity. At v1.0-rc.1 (May 27, 2026) with ~500K unique nodes monthly on the public relay network.

## Core Architecture

- **Endpoint**: Central object. Binds to network, accepts/initiates connections
- **Identity**: Each endpoint has a `SecretKey` and derived `PublicKey` (used as `NodeId`)
- **Transport**: QUIC-based (via noq, n0's fork of quinn) with multiplexed streams
- **Connections**: `ep.connect(addr, ALPN)` yields `Connection`, then `conn.open_bi()` / `conn.open_uni()` for streams
- **Lazy streams**: Receiver only sees stream when data is sent

## NAT Traversal

- Connections first route through a Relay server (encrypted passthrough only -- relays cannot decrypt)
- Then attempt hole-punching for direct P2P
- Off-path probes, stale connection ID retirement, path revalidation during traversal
- Automatic path migration (WiFi to LTE switches)
- PTO capped at 2 seconds post-handshake for fast recovery

## Authentication Model

- Mutual authentication via SecretKey/PublicKey pairs at connection time
- No TLS certificate chains needed
- Application-level code decides which NodeIds to trust
- Analogous to SSH host keys but simpler -- just public key identity

## irpc: RPC Framework for Iroh (v0.16.0)

Purpose-built RPC framework that eliminates boilerplate:

- `#[rpc_requests]` macro generates client/server glue
- Supports: oneshot (unary RPC), mpsc (server streaming), bidirectional streaming
- Serialization: Postcard (compact binary) with varint length-prefixing
- **Transport transparency**: Same `Client<S>` type works locally (tokio channels) and remotely (QUIC streams)
- Only serializes when crossing process boundaries -- zero-cost for in-process calls
- Requires serializable errors (recommend `serde-error` for prototyping)

## Discovery Options

- DNS-based discovery
- mDNS for local network
- DHT
- Gossip protocol
- Tickets (QR-code-encodable addresses: NodeId + relay URL + addresses)

## Real-World Validation: Paycode

Payment terminals at Mexican highway toll booths connected via iroh:
- No port forwarding available (mixed connectivity, NAT constraints)
- QR ticket encodes NodeId + relay URL for bootstrapping
- "Blind command and control channel" -- encrypted, raw data never exposed
- Developer integrated in one month, called it "super easy to use"

## Iroh vs SSH for ehash GUI

| Dimension | SSH | Iroh |
|-----------|-----|------|
| NAT traversal | Requires port forwarding | Built-in hole punching + relay fallback |
| Identity | Host keys + user credentials | NodeId (ed25519 public key) - mutual auth |
| Transport | TCP | QUIC (multiplexed, 0-RTT reconnect) |
| RPC framework | None (raw exec) | irpc with typed services |
| Discovery | DNS/IP required | DHT, DNS, mDNS, gossip, tickets |
| Setup complexity | Known, manual for NAT | Single Endpoint::bind() + connect by NodeId |
| Maturity | Decades | v1.0-rc.1, ~500K nodes |
| Reconnection | Manual | Automatic path migration |

## Architectural Fit for ehash

An egui controller could connect to remote ehash-mint/ehash-jdc daemons by their NodeId alone. The irpc crate provides typed RPC (start/stop daemon, get status, stream logs) that works identically for local development and remote production. Mutual-auth model (controller trusts specific daemon NodeIds) maps cleanly to ehash's security requirements.
