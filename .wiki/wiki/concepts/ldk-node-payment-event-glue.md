---
title: "ldk-node Payment Event Glue (BOLT11 + BOLT12 unified)"
category: concept
sources:
  - raw/articles/2026-05-28-glue-ldk-node-event-and-paymentkind.md
  - raw/repos/2026-05-28-cdk-ldk-node-event-handler.md
created: 2026-05-28
updated: 2026-05-28
tags: [ldk-node, cdk-ldk-node, payment-event, paymentkind, paymentidentifier, bolt11, bolt12, keyset-rotation]
aliases: [payment event handler, lnurl rotation trigger, ldk event glue]
confidence: high
volatility: warm
verified: 2026-05-28
summary: "ldk-node emits a single Event::PaymentReceived for both BOLT11 and BOLT12; cdk-ldk-node already discriminates and broadcasts a unified PaymentIdentifier (PaymentHash vs OfferId). e# inherits this via wait_payment_event() — adding LNURL needs only a side-table mapping invoice payment_hash to 'this is LNURL, rotate.'"
---

# ldk-node Payment Event Glue (BOLT11 + BOLT12 unified)

> The mint already rotates keysets when its reusable BOLT12 offer is paid. The new [[lnurl-payments-implementation-rust|LNURL-pay endpoint]] ([LNURL-pay endpoint](../concepts/lnurl-payments-implementation-rust.md)) generates BOLT11 invoices. Both must funnel into the same rotation trigger — and most of the plumbing already exists upstream.

## The ldk-node side

`ldk_node::Event::PaymentReceived` fires for **both BOLT11 and BOLT12** inbound payments:

```rust
PaymentReceived {
    payment_id:     Option<PaymentId>,
    payment_hash:   PaymentHash,
    amount_msat:    u64,
    custom_records: Vec<CustomTlvRecord>,
}
```

There is **no `payment_kind` on the event itself.** To discover the kind, call `node.payment(&payment_id)` and pattern-match on `PaymentDetails.kind`:

```rust
match details.kind {
    PaymentKind::Bolt11        { hash, preimage, secret }                                      => /* BOLT11 */,
    PaymentKind::Bolt11Jit     { hash, preimage, secret, counterparty_skimmed_fee_msat, .. }   => /* JIT */,
    PaymentKind::Bolt12Offer   { hash, preimage, secret, offer_id, payer_note, quantity }     => /* BOLT12 */,
    PaymentKind::Bolt12Refund  { hash, preimage, secret, payer_note, quantity }               => /* refund */,
    PaymentKind::Spontaneous   { hash, preimage }                                              => /* keysend */,
    PaymentKind::Onchain       { txid, status }                                                 => /* on-chain */,
}
```

`Bolt12Offer.offer_id: OfferId` is the natural key for the existing reusable-offer rotation logic; BOLT11 only carries `hash`, which is the key to correlate back to an LNURL side-table.

## What cdk-ldk-node already does

The good news: **the CDK fork already normalizes both into a unified surface.** Its event handler runs:

```rust
let details = match node.payment(&payment_id) { Some(d) => d, None => return };
let (identifier, _label) = match details.kind {
    PaymentKind::Bolt11 { hash, .. } =>
        (PaymentIdentifier::PaymentHash(hash.0), hash.to_string()),
    PaymentKind::Bolt12Offer { hash: Some(h), offer_id, .. } =>
        (PaymentIdentifier::OfferId(offer_id.to_string()), h.to_string()),
    _ => return,  // drops Bolt12Refund, Spontaneous, Bolt11Jit etc.
};
```

It then broadcasts `cdk_common::payment::Event::PaymentReceived(...)` over a tokio broadcast channel. **e# already subscribes via `wait_payment_event()`.** No new event-loop code in e# is needed.

One caveat inherited from cdk-ldk-node: `Bolt12Offer.hash` is `Option<PaymentHash>` — the handler returns early when `None` (can happen on blinded/async paths). Also: `Bolt12Refund`, `Spontaneous`, `Bolt11Jit` arms are silently dropped.

## What e# needs to change

The existing rotation trigger in `crates/ehash-mint/src/ldk/mod.rs` watches the reusable offer's `OfferId`. To unify with LNURL it must additionally accept `PaymentIdentifier::PaymentHash(...)` events whose hash matches an outstanding LNURL-issued BOLT11 invoice. Two strategies:

| Strategy | Pros | Cons |
|---|---|---|
| **Side-table** `HashMap<PaymentHash, LnurlInvoiceMeta>` populated when `Bolt11Payment::receive` mints an invoice for an LNURL request; check in rotation trigger | Precise — only LNURL-originated BOLT11s rotate; cleanly distinguishes ad-hoc payments | One more bit of state to manage, must be persisted across restarts (same DB as keyset-lifecycle, or in-memory if losing in-flight invoices on restart is acceptable) |
| **Rotate on any incoming BOLT11** | One-line change — no side-table | Greedy: a stray payment (test, accidental, future API addition) would trigger rotation |

**The side-table approach is recommended** for a money-handling service where rotation has real cost (keyset churn, melt-window timing). The same SQLite database that holds the keyset-lifecycle state is the natural home.

## Settlement reads for LUD-21

For [[lud-21-payment-verification|LUD-21 verify]] ([LUD-21 verify](../concepts/lud-21-payment-verification.md)), read settlement state from this same post-event store (the broadcast subscriber writes to it), not from in-flight HTLC state. There's a small window between LN settlement and the event-handler updating the store; the verify endpoint must consume the post-event view to avoid inconsistent results.

## See Also

- [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md)) — populates the side-table at invoice mint time
- [[lud-21-payment-verification|LUD-21 Payment Verification]] ([LUD-21 Payment Verification](../concepts/lud-21-payment-verification.md)) — reads from this same store
- [[bitcoin-lightning-mint-operations|Bitcoin/Lightning/Mint Operations]] ([Bitcoin/Lightning/Mint Operations](../concepts/bitcoin-lightning-mint-operations.md)) — keyset-rotation context
- [[mint-liquidity-threshold-tuning|Mint Liquidity Threshold Tuning]] ([Mint Liquidity Threshold Tuning](../concepts/mint-liquidity-threshold-tuning.md)) — what these events trigger
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [ldk-node Event + PaymentKind](../../raw/articles/2026-05-28-glue-ldk-node-event-and-paymentkind.md) — the upstream API surface
- [cdk-ldk-node event handler](../../raw/repos/2026-05-28-cdk-ldk-node-event-handler.md) — the unified `PaymentIdentifier` broadcast e# already subscribes to
