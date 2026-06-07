---
title: "LUD-21 Payment Verification"
category: concept
sources:
  - raw/articles/2026-05-28-lud21-spec.md
  - raw/articles/2026-05-28-lud21-implementation-and-ldk-node.md
created: 2026-05-28
updated: 2026-05-28
tags: [lnurl, lud-21, verify, settlement, preimage, alby, phoenix]
aliases: [lud-21, lnurl verify, payment verification]
confidence: high
volatility: warm
verified: 2026-05-28
summary: "LUD-21 adds an optional verify URL to the LNURL-pay callback response so payers (and downstream consumers) can poll for settlement and retrieve the preimage. Implementation: bind the URL to a specific desc_hash to prevent cross-invoice probing."
---

# LUD-21 Payment Verification

> [[lnurl-pay-spec|LNURL-pay (LUD-06)]] ([LNURL-pay (LUD-06)](../concepts/lnurl-pay-spec.md)) yields a BOLT11 invoice but doesn't tell the payer when it settles. LUD-21 closes that loop with an optional `verify` URL the wallet polls for settlement status. **Alby** and **Phoenix** LNURL-pay flows call it.

## The wire shape

The mint adds a `verify` field (URL string) to the LNURL-pay callback response alongside `pr`, `routes`, `status`. The path is **opaque** to the wallet — any layout works, but the convention (from `benthecarman/lnurl-server`) is `/verify/{desc_hash}/{pay_hash}`.

GET to the verify URL returns one of three shapes:

```json
// Settled:
{ "status":"OK", "settled":true, "preimage":"<hex>", "pr":"lnbc10..." }

// Unsettled (still pending):
{ "status":"OK", "settled":false, "preimage":null, "pr":"lnbc10..." }

// Error:
{ "status":"ERROR", "reason":"Not found" }
```

**Preimage MUST be null until settlement** — it's the cryptographic proof-of-payment. Revealing it pre-settlement breaks the contract.

## The implementation pattern

Two pieces of plumbing on top of the existing LNURL-pay endpoint:

1. **Include `verify` in the callback response.** When the LNURL callback (see [[lnurl-payments-implementation-rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md))) returns `{pr, routes}`, add `verify: "<base>/verify/<desc_hash>/<pay_hash>"`. Both hashes are already known at that point.

2. **Serve the verify route** as a new axum handler. Following the `lnurl-server` template:
   - Hex-decode both `desc_hash` and `pay_hash`; error on invalid hex.
   - Look up the payment via `node.bolt11_payment().payment(payment_hash) -> Option<PaymentDetails>` (the ldk-node equivalent of LND's `lookup_invoice`).
   - **Critical security check**: compare the returned BOLT11's description-hash against the path's `desc_hash`. **Mismatch is an error.** Without this, anyone who knows a payment hash could probe the verify URL for unrelated invoices and exfiltrate their preimages.
   - Map `PaymentDetails.status`: `Succeeded` → `{settled:true, preimage}`; pending → `{settled:false, preimage:null}`.

## Race condition to handle

There's a window between Lightning settlement and the local `PaymentDetails` store being updated by the event handler (see [[ldk-node-payment-event-glue]] ([ldk-node Payment Event Glue](../concepts/ldk-node-payment-event-glue.md))). **Read settlement from the post-event store, not from in-flight HTLC state** — otherwise the verify endpoint can return inconsistent results.

## Why bother

- Wallets that call verify (Alby, Phoenix) display a clean "paid" UI; without it they may stall in "pending" indefinitely.
- The mint can expose the verify URL to **upstream pool operators** as a programmatic way to confirm a specific funding payment settled — useful for reconciliation across the pool→mint boundary.
- It's a small surface (one route, one DB lookup, one hash compare) for substantial UX/integration value.

## Open question for e#

For solo-mining / coinbase-funded keysets, what does "settled" mean — Lightning settlement (immediate) vs. coinbase confirmation depth (100 blocks)? The base LUD-21 shape is binary settled. e# may want a separate non-LUD-21 endpoint for chain-confirmation polling so the verify URL stays standards-compliant.

## See Also

- [[lnurl-pay-spec|LNURL-pay (LUD-06)]] ([LNURL-pay (LUD-06)](../concepts/lnurl-pay-spec.md)) — what verify extends
- [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md)) — the callback adds `verify` here
- [[ldk-node-payment-event-glue|ldk-node Payment Event Glue]] ([ldk-node Payment Event Glue](../concepts/ldk-node-payment-event-glue.md)) — the event handler that drives the settlement transition
- [[lnurl-extensions-and-pitfalls|LNURL Extensions & Pitfalls]] ([LNURL Extensions & Pitfalls](../concepts/lnurl-extensions-and-pitfalls.md))
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [LUD-21 spec](../../raw/articles/2026-05-28-lud21-spec.md) — wire format, settled/preimage semantics
- [LUD-21 implementation + ldk-node mapping](../../raw/articles/2026-05-28-lud21-implementation-and-ldk-node.md) — desc_hash-binding, race-condition trap, ldk-node status APIs
