---
title: "LDK Node LSPS Integration (cdk-ldk-node Gap)"
type: concept
tags: [ldk-node, lsps, cdk-ldk-node, integration, liquidity, ehash-mint]
created: 2026-06-21
updated: 2026-06-21
confidence: high
sources:
  - raw/articles/2026-06-21-ldk-node-lsps-client-api.md
---

# LDK Node LSPS Integration

LDK Node v0.7.0 provides complete LSPS1/2 client support. The e# project's dependency chain (cdk-ldk-node → LDK Node → lightning-liquidity) has the capability but doesn't expose it at the CDK layer yet.

## Available APIs

### Builder (Configuration)

```rust
// LSPS1: Pre-purchase a channel
builder.set_liquidity_source_lsps1(node_id, address, token);

// LSPS2: JIT channels on incoming payment
builder.set_liquidity_source_lsps2(node_id, address, token);
```

Both auto-add LSP to `trusted_peers_0conf`.

### Runtime: LSPS1 (Channel Purchase)

```rust
node.lsps1_liquidity().request_channel(
    lsp_balance_sat,       // inbound from LSP
    client_balance_sat,    // client contribution
    channel_expiry_blocks, // lease duration
    announce_channel,      // public/private
) -> Result<LSPS1OrderStatus, Error>
```

### Runtime: LSPS2 (JIT Receive)

```rust
node.bolt11_payment().receive_via_jit_channel(
    amount_msat, &description, expiry_secs, max_fee_limit
) -> Result<Bolt11Invoice, Error>
```

## The Gap: cdk-ldk-node

`CdkLdkNodeBuilder` currently calls LDK Node Builder for network, chain source, gossip, addresses — but **never** calls `set_liquidity_source_lsps1/lsps2`.

### Fix (~50 lines)

1. Add builder methods to `CdkLdkNodeBuilder`:
   ```rust
   pub fn with_lsps1_liquidity_source(
       mut self, node_id: PublicKey, address: SocketAddress, token: Option<String>
   ) -> Self
   ```

2. In `build()`, pass through to LDK Node builder

3. Add to ehash-mint config:
   ```toml
   [ldk.lsp]
   enabled = true
   node_id = "03..."
   address = "ip:port"
   protocol = "lsps1"
   ```

## Recommendation for e#

**LSPS1** is the right choice for the mint:
- Pool payouts are predictable/scheduled (not spontaneous)
- Pre-provisioned inbound avoids JIT latency on first payment
- Single `request_channel()` call on startup or via CLI
- Pay LSP invoice → channel opens → mint receives pool payouts

LSPS2 could supplement for unexpected inbound, but LSPS1 is primary.

## Known LSPS-Compliant LSPs

- **OLYMPUS (Zeus)**: LSPS1 + LSPS2
- **Blocktank (Synonym)**: LSPS1
- **C= (c-equals)**: LSPS2

## See Also

- [[lsps-protocol-stack]] — Full LSPS protocol details
- [[lsp-economics-and-fee-models]] — Fee comparison across providers
- [[ldk-splicing-status]] — Splicing as alternative liquidity management
- [[bolt12-vs-lnurl-receive-rails]] — Current e# payment receiving architecture
- [[ldk-node-payment-event-glue]] — How LDK Node handles payment events
