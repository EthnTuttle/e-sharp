---
title: "LDK Splicing: Status and API"
type: concept
tags: [ldk, splicing, rust-lightning, ldk-node, channel-management]
created: 2026-06-21
updated: 2026-06-21
confidence: high
sources:
  - raw/articles/2026-06-21-ldk-splicing-implementation.md
---

# LDK Splicing: Status and API

Splicing shipped in **LDK v0.2** (November 2025) and is exposed via **LDK Node v0.7.0** (December 2025) as experimental `splice_in()`/`splice_out()` methods. Active hardening for v0.3 throughout 2026.

## What Splicing Enables

- Resize channels without closing (add/remove funds dynamically)
- Single-channel-per-user model (Phoenix 3rd-gen style)
- On-chain withdrawals without channel close (splice-out)
- Inbound capacity increases without new channel (splice-in)

## API

### LDK Node (High-Level)

```rust
node.splice_in(
    &user_channel_id,
    counterparty_node_id,
    splice_amount_sats,
)?;

node.splice_out(
    &user_channel_id,
    counterparty_node_id,
    &address,
    splice_amount_sats,
)?;
```

### rust-lightning (Low-Level)

```rust
channel_manager.splice_channel(
    &channel_id, &peer_pubkey,
    SpliceContribution::splice_in(amount, inputs),
    funding_feerate_per_kw,
    locktime,
)?;
```

Events: `SplicePending`, `FundingTransactionReadyForSigning`, `SpliceFailed`, `ChannelReady`.

## Implementation Status

| Component | Status |
|-----------|--------|
| Quiescence (STFU) | Fully implemented (Aug 2025) |
| Splice-in | Shipped v0.2 (PR #3736) |
| Splice-out | Shipped v0.2 (PR #3979) |
| Quiescence integration | Shipped v0.2 (PR #4019) |
| Production feature bits (62/63) | Feb 2026 (PR #4387) |
| RBF for splice txs | In progress (PR #4427, LDK Node #888) |
| LSPS2 + splice integration | Tracked (LDK Node #763) |
| Tracking issue (v0.3 completion) | #4284 (~80% done) |

## Interop

| Peer | Status |
|------|--------|
| CLN | Test harness exists, splice test not passing (Docker issue) |
| Eclair | Blocked — Eclair uses custom feature bit 154 instead of standard 62/63 |
| LND | No splicing support |

Changelog: "expected to be compatible with Eclair and future versions of CLN" — tests disabled pending upstream fixes.

## Caveats

- Still marked **experimental** in LDK Node
- "Once a channel has been spliced, LDK can no longer be downgraded"
- Splice txs may be misclassified in LDK Node's payment store
- cdk-ldk-node doesn't expose splice APIs yet (same gap as LSPS)

## Relevance to e#

Available in the dependency chain but not exposed by cdk-ldk-node. For the mint:
- **Near-term**: LSPS1 channel purchase is more appropriate (predictable inbound)
- **Medium-term**: Splicing could dynamically resize the mint's channel as payout volumes change
- **Long-term**: LSPS2 + splice integration (LDK Node #763) would enable on-the-fly funding

## See Also

- [[ldk-node-lsps-integration]] — LSPS client API (same exposure gap)
- [[lsp-landscape-and-market]] — Phoenix splicing architecture context
- [[channel-factories-and-scaling]] — Factories as next step beyond splicing
