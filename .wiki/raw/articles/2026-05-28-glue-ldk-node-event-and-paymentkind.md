---
title: "ldk-node payment-event surface: Event::PaymentReceived + PaymentKind discriminator"
source: "https://docs.rs/ldk-node/latest/ldk_node/enum.Event.html"
type: articles
ingested: 2026-05-28
tags: [ldk-node, event, paymentreceived, paymentkind, bolt11, bolt12, discriminator]
summary: "ldk-node emits a single Event::PaymentReceived for both BOLT11 and BOLT12 inbound payments. To discriminate, call node.payment(&payment_id) and match on PaymentDetails.kind (Bolt11, Bolt12Offer, Bolt12Refund, Spontaneous, Bolt11Jit, Onchain)."
credibility: high
secondary_source: "https://docs.rs/ldk-node/latest/ldk_node/payment/enum.PaymentKind.html"
---

# ldk-node payment-event surface

Path: **glue**. The unification point for BOLT11 (LNURL) and BOLT12 (existing offer) payment handling.

## Key findings

- `Event::PaymentReceived { payment_id: Option<PaymentId>, payment_hash: PaymentHash, amount_msat: u64, custom_records: Vec<CustomTlvRecord> }` fires for **BOTH BOLT11 and BOLT12** inbound payments.
- **No `payment_kind` field on the event itself** — the event handler alone cannot distinguish BOLT11 from BOLT12.
- Other variants: `PaymentSuccessful`, `PaymentFailed`, `PaymentClaimable` (manual claim), `PaymentForwarded`.
- **The discriminator pattern**: after receiving `Event::PaymentReceived { payment_id, .. }`, call `node.payment(&payment_id)` → match `details.kind` (a `PaymentKind` enum) to discover BOLT11 vs BOLT12.
- **`PaymentKind` variants**:
  - `Onchain { txid, status }`
  - `Bolt11 { hash, preimage, secret }`
  - `Bolt11Jit { hash, preimage, secret, counterparty_skimmed_fee_msat, lsp_fee_limits }`
  - `Bolt12Offer { hash, preimage, secret, offer_id, payer_note, quantity }`
  - `Bolt12Refund { hash, preimage, secret, payer_note, quantity }`
  - `Spontaneous { hash, preimage }`
- `Bolt12Offer.offer_id: OfferId` is the natural key for routing to e#'s existing reusable-offer rotation logic. BOLT11 only carries `hash` (`PaymentHash`) — that's the key to correlate back to whatever side-table you keep for LNURL-issued invoices.
- Event-loop contract: `next_event()` / `next_event_async()` / `wait_next_event()` returns the same event repeatedly until `event_handled()` is called.

## Relevance to e#

This is the API the rotation trigger hangs off. A side-table mapping `PaymentHash -> LnurlInvoiceMeta` (populated when `Bolt11Payment::receive` is called for an LNURL request) lets the handler distinguish "LNURL-originated BOLT11 → rotate" from "plain BOLT11 → maybe don't rotate."
