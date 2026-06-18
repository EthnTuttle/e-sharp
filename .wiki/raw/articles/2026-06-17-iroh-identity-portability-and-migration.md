---
title: "Iroh Identity Portability and Node Migration"
source: https://docs.iroh.computer/connecting/creating-endpoint + https://iroh.computer/blog/healing-connections + https://docs.iroh.computer/concepts/address-lookup
type: article
tags: [iroh, migration, identity, discovery, reconnection, p2p]
ingested: 2026-06-17
quality: 5
summary: "Iroh EndpointIds are fully portable between machines via SecretKey copy. Discovery auto-publishes new addresses. Connected peers heal within ~5s via ping interval. Relay provides immediate fallback."
---

# Iroh Identity Portability and Node Migration

## Key Persistence Mechanism

- Default: `Endpoint::builder()` generates a new random identity on every launch
- Persistent identity: load `SecretKey` from disk (32-byte file) and pass to builder via `.secret_key(key)`
- Moving `iroh.key` (32 bytes) to a new machine preserves the EndpointId/NodeId exactly
- Key is a simple Ed25519 signing key with no hardware binding — fully portable
- Key used at 3 points: raw-public-key TLS handshakes, signing pkarr records, relay auth

## Discovery Update After Migration

- Three discovery mechanisms: DNS/Pkarr (default, enabled), mDNS (local), DHT (BitTorrent Mainline)
- DNS lookup format: `_iroh.<z32-endpoint-id>.<origin-domain> TXT` returns `relay=<url>` and `addr=<addr>`
- Endpoints **automatically publish** updated addressing information when they join networks
- On new machine startup: endpoint binds, discovers its new addresses, publishes to Pkarr/DNS
- "As long as iroh has an EndpointId and its associated relay URL, we can dial that endpoint"

## Connection Healing After Network Change

- Connections are correlated with NodeId, not IP address
- **With relay**: Network monitoring triggers netcheck probes → `CallMeMaybe` discovery messages with new addresses → remote updates address book → connection migrates
- **Without relay**: Ping messages every 5 seconds communicate address changes. Remote associates NodeId with new IP within ~5 seconds
- Relay connection persists as fallback, "maintaining a relayed connection" during migration
- Iroh does NOT use QUIC connection migration (RFC 9000 server migration is not supported); it uses its own overlay-layer healing

## Migration Reconnection Timeline

| Phase | Duration |
|-------|----------|
| Old machine stops | Instant |
| New machine starts + publishes to Pkarr | 1-3s |
| Connected peers detect drop | ~5s (ping interval) |
| Peers resolve new address via DNS/relay | 1-5s |
| New QUIC handshake | <1s |
| **Total reconnection** | **~5-10s** |

## Implications for ehash Migration

- Copy `<config_dir>/iroh.key` (32 bytes) to new machine → same NodeId
- Mobile/GUI clients connecting by NodeId need zero reconfiguration
- Existing QUIC connections WILL break (not graceful handoff)
- But automatic rediscovery + reconnection means near-zero manual intervention
- Relay fallback ensures connectivity even before direct P2P path is established

## QUIC Server Migration Constraint (RFC 9000 §9)

- "Only clients are able to migrate in this version of QUIC"
- Server CAN use `preferred_address` transport parameter during handshake (connection establishment only)
- Connection IDs decouple connections from IP addresses for client-side migration
- For server migration: existing connections break, clients must reconnect
- Iroh's value: discovery layer routes by public key, so clients find server at new address without config changes
