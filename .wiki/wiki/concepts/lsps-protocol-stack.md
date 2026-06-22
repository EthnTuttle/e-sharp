---
title: "LSPS Protocol Stack"
type: concept
tags: [lsp, lsps, protocol, specifications, jit-channels]
created: 2026-06-21
updated: 2026-06-21
confidence: high
sources:
  - raw/articles/2026-06-21-lsps-specification-family.md
  - raw/articles/2026-06-21-lightning-liquidity-crate.md
---

# LSPS Protocol Stack

The Lightning Service Provider Specifications (LSPS) define a four-layer protocol enabling interoperable liquidity provisioning between Lightning wallets and service providers. Finalized as bLIPs in December 2024 after 2.5 years of working group collaboration.

## Architecture

```
┌─────────────────────────────────────────┐
│  LSPS5 (bLIP-55) — Webhook Notifications│  Mobile wake-up
├─────────────────────────────────────────┤
│  LSPS2 (bLIP-52) — JIT Channels        │  Receive-triggered channel open
│  LSPS1 (bLIP-51) — Channel Purchase    │  Pre-paid channel open
├─────────────────────────────────────────┤
│  LSPS0 (bLIP-50) — Transport           │  JSON-RPC 2.0 over BOLT8
├─────────────────────────────────────────┤
│  Lightning Network (BOLT8 message 37913)│  Existing peer transport
└─────────────────────────────────────────┘
```

## LSPS0: Transport

JSON-RPC 2.0 over BOLT8 message ID 37913. No HTTP/gRPC dependency — all communication uses existing Lightning peer connections.

- **Discovery**: Feature bit 729 (`option_supports_lsps`) in `node_announcement`
- **Protocol listing**: `lsps0.list_protocols` returns supported spec numbers
- **Data encoding**: Amounts as strings (`_msat`/`_sat`), SCIDs as `BBBxTTTxOOO`, timestamps as ISO 8601
- **Versioning**: Backwards-compatible only; breaking changes require new LSPS number

## LSPS1: Channel Purchase

Pre-payment model — client pays upfront, LSP opens a channel with specified parameters.

**Flow**: `get_info` → `create_order` → payment (BOLT11/BOLT12/on-chain) → channel opens

Key parameters:
- `lsp_balance_sat`: Inbound liquidity for client
- `client_balance_sat`: Push amount to client
- `channel_expiry_blocks`: Guaranteed lease duration
- `fee_total_sat`: Total opening fee

Trust model: Non-atomic ("client trusts LSP to deliver").

## LSPS2: JIT Channels

Channel opened **in response to incoming payment**. Client pays for inbound liquidity via fee deduction from first received payment.

**Flow**: `get_info` → `buy` (returns fake SCID) → client creates invoice with SCID route hint → payer sends → LSP intercepts HTLC → opens 0-conf channel → forwards payment minus fee

Fee formula: `max(min_fee_msat, payment_size × proportional_ppm / 1,000,000)`

Two trust models:
1. "LSP trusts client" (default): LSP broadcasts funding immediately
2. "Client trusts LSP": Client releases preimage immediately

## LSPS5: Webhook Notifications

Solves mobile suspension problem. LSP sends signed HTTPS push notifications when client is offline.

Notification types: `payment_incoming`, `expiry_soon`, `liquidity_management_request`, `onion_message_incoming`

## Reference Implementation

The `lightning-liquidity` crate in rust-lightning provides both client and service-side handlers:
- `LiquidityManager` as LDK `CustomMessageHandler`
- Client-side: production-ready
- Service-side: beta

## Relevance to e#

The e# project uses `cdk-ldk-node` which depends on LDK Node, which depends on `lightning-liquidity`. Integration paths:
- **As client**: Use LSPS1/2 to acquire inbound liquidity for the mint's LN node
- **As service**: Provision channels to miners (beta, significant capital requirements)

## See Also

- [[lightning-liquidity-ldk-integration]] — Implementation details
- [[zero-conf-jit-channel-mechanics]] — How JIT channels work technically
- [[lsp-economics-and-fee-models]] — Fee structures across providers
- [[bolt12-vs-lnurl-receive-rails]] — How the mint currently receives payments
