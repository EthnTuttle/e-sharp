---
title: "lightning-liquidity: LDK's LSPS Reference Implementation"
source: https://github.com/lightningdevkit/rust-lightning/tree/main/lightning-liquidity
type: article
tags: [ldk, lsps, rust, implementation, lightning-liquidity]
date: 2026-06-21
confidence: high
summary: "The canonical Rust implementation of LSPS0/1/2/5 for both client and service sides, part of the rust-lightning monorepo. Provides LiquidityManager as a CustomMessageHandler with event-driven architecture."
---

# lightning-liquidity Crate

The `lightning-liquidity` crate is the reference implementation for all finalized LSPS specifications in Rust. It is part of the official LDK/rust-lightning repository.

## History

- Originally lived at `github.com/lightningdevkit/ldk-lsp-client` (separate repo)
- Archived January 6, 2025 and merged into the main `rust-lightning` monorepo at `lightning-liquidity/`
- Current version: 0.2.3
- License: MIT OR Apache-2.0
- Used by LDK Node (depends on lightning-liquidity v0.2.0)

## Architecture

### Core Type: LiquidityManager

The `LiquidityManager` is configured as LDK's `CustomMessageHandler`, intercepting BOLT8 messages on ID 37913 and routing them to the appropriate LSPS protocol handler.

### Handler Accessors

- `lsps1_client_handler()` — Client-side LSPS1 (channel purchase)
- `lsps2_client_handler()` — Client-side LSPS2 (JIT channel requests)
- `lsps2_service_handler()` — Server-side LSPS2 (JIT channel provisioning)
- `lsps5_client_handler()` — Client-side LSPS5 (webhook registration)
- `lsps5_service_handler()` — Server-side LSPS5 (webhook delivery)

### Event-Driven Architecture

Protocol updates are delivered via `LiquidityManager::next_event()`. This integrates with LDK's standard event loop pattern — poll for events, handle them, repeat.

### Module Structure

```
lightning-liquidity/
├── src/
│   ├── lsps0/        # Transport layer
│   ├── lsps1/        # Channel purchase
│   ├── lsps2/        # JIT channels
│   ├── lsps5/        # Webhooks
│   ├── events/       # Event types
│   ├── manager.rs    # LiquidityManager
│   └── persist.rs    # State persistence
```

## Status

- **Client-side**: Production-ready
- **Service-side**: Beta

## HTLC Interception (LSP Service Implementation)

For building an LSP server, LDK exposes the `HTLCIntercepted` event:

### Creating Intercept SCIDs

`ChannelManager::get_intercept_scid()` creates fake SCIDs that trigger interception when a payment routes through them. Requires `UserConfig::accept_intercept_htlcs` config.

### HTLCIntercepted Event Fields

- `intercept_id`: ID for LDK to identify which HTLC is being handled
- `requested_next_hop_scid`: The fake SCID programmed as next hop
- `payment_hash`: The payment hash
- `inbound_amount_msat`: Amount received on inbound edge
- `expected_outbound_amount_msat`: Amount payer intended for next node

### Handler Actions (must call one)

- `ChannelManager::forward_intercepted_htlc` — Continue routing (optionally with reduced amount for fee extraction)
- `ChannelManager::fail_intercepted_htlc` — Reject the HTLC

### LSP Use Cases

- Dynamic channel opening (JIT channels) — open channel to client, then forward
- Custom fee structures — "you might take a fee by forwarding less than this amount"
- Real-time routing decisions
- Accept/reject based on custom logic

### Persistence

The event is persistent — "will eventually be replayed after failures-to-handle" across restarts.

## Key LDK PRs for LSP Support

- **LDK #1835**: SCID namespace for intercepted HTLCs
- **LDK #2319**: Allowing underfunded HTLC acceptance
- **LDK #2715**: Further underfunded HTLC support
- **LDK #3649** (March 2025): Added BOLT12 offer support for LSP payments (per bLIPs #59)
- **LDK #3623**: Automatic encrypted peer storage backups

## Integration with LDK Node

LDK Node (the higher-level wrapper) depends on `lightning-liquidity` v0.2.0 and exposes simplified LSP client APIs. This is likely the integration path for `cdk-ldk-node` and similar projects.

## Relevance to e# Project

The `cdk-ldk-node` dependency in e# already uses LDK Node, which in turn depends on lightning-liquidity. If e# wanted to consume LSP services (e.g., to receive inbound liquidity for the mint's LN node), the integration path would be through LDK Node's LSPS client APIs. If e# wanted to ACT as an LSP (provisioning channels to miners), the service-side handlers are available but in beta.
