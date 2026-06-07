---
title: "cdk-ldk-node event handler — already unifies BOLT11 + BOLT12"
source: "https://github.com/cashubtc/cdk/tree/main/crates/cdk-ldk-node"
type: repos
ingested: 2026-05-28
tags: [cdk, cdk-ldk-node, paymentidentifier, wait-payment-event, bolt11, bolt12, event-handler]
summary: "cdk-ldk-node already match-arms Event::PaymentReceived → PaymentKind into a unified PaymentIdentifier enum (PaymentHash for BOLT11, OfferId for BOLT12). e# inherits this via wait_payment_event() — no new event-loop code needed."
credibility: high
---

# cdk-ldk-node event handler

Path: **glue**. The exact upstream code that e# already depends on for payment events.

## Key findings

- The CDK fork's `cdk-ldk-node` implements an event loop that:
  - Spawns `tokio::spawn` with `tokio::select!` between `cancel_token.cancelled()` and `node.next_event_async()`.
  - On `Event::PaymentReceived`, calls `node.payment(&payment_id)` and pattern-matches on `details.kind`:
    ```rust
    let details = match node.payment(&payment_id) { Some(d) => d, None => return };
    let (identifier, label) = match details.kind {
        PaymentKind::Bolt11 { hash, .. } =>
            (PaymentIdentifier::PaymentHash(hash.0), hash.to_string()),
        PaymentKind::Bolt12Offer { hash: Some(h), offer_id, .. } =>
            (PaymentIdentifier::OfferId(offer_id.to_string()), h.to_string()),
        _ => return,  // drops Bolt12Refund, Spontaneous, Bolt11Jit etc.
    };
    ```
  - Calls `node.event_handled()` after dispatch.
  - Broadcasts `cdk_common::payment::Event::PaymentReceived(...)` over a tokio broadcast channel via `wait_payment_event()`.
- **`WaitPaymentResponse` carries `PaymentIdentifier { PaymentHash(...), OfferId(...) }`** — **CDK already exposes the unified surface**. e# subscribes via `wait_payment_event()`.
- Caveat: `Bolt12Offer.hash` is `Option<PaymentHash>` — cdk-ldk-node returns early when `None`, which can happen for blinded/async paths. e# inherits this limitation.
- Dropped variants: `Bolt12Refund`, `Spontaneous`, `Bolt11Jit` — logs "not supported."

## Relevance to e#

**No new event-loop code is needed in e#.** The existing rotation trigger in `crates/ehash-mint/src/ldk/mod.rs` consumes the CDK broadcast — it just needs to additionally accept `PaymentIdentifier::PaymentHash(...)` arms whose hash matches an outstanding LNURL-issued invoice. The side-table `HashMap<PaymentHash, LnurlInvoiceMeta>` is the lightweight glue.
