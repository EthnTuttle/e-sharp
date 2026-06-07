---
title: "LUD-21 implementation: lnurl-server pattern + ldk-node status APIs"
source: "https://github.com/benthecarman/lnurl-server/blob/master/src/routes.rs"
type: articles
ingested: 2026-05-28
tags: [lnurl, lud-21, lnurl-server, ldk-node, payment-status, implementation]
summary: "benthecarman/lnurl-server implements /verify/{desc_hash}/{pay_hash} that binds the verify URL to a specific metadata (security default, prevents cross-invoice probing). ldk-node equivalent: PaymentSuccessful event + Bolt11Payment::payment(hash) status query."
credibility: high
secondary_source: "https://lightningdevkit.org/building-a-node-with-ldk/sending-payments/"
---

# LUD-21 implementation pattern (lnurl-server + ldk-node)

Path: **lud21**. How to actually build it.

## benthecarman/lnurl-server pattern

- Route: `.route("/verify/:desc_hash/:pay_hash", get(verify))`. Sibling routes: `/get-invoice/:hash`, `/.well-known/lnurlp/:name`, `/health-check`.
- Verify handler flow:
  1. Hex-decode both `desc_hash` and `pay_hash` (error on invalid hex).
  2. Look up the invoice in the node by payment_hash (LND: `lookup_invoice`).
  3. **Compare the returned BOLT11's description-hash against the path's `desc_hash`**. Mismatch = error. **This binds the verify URL to a specific metadata — prevents cross-invoice probing for unrelated payments' preimages.**
  4. Check settlement (`InvoiceState::Settled` + preimage present).
  5. Return `{settled:true, preimage}` / `{settled:false}` / `{status:"ERROR"}`.

## ldk-node mapping

- LND `lookup_invoice` → ldk-node `Bolt11Payment::payment(payment_hash) -> Option<PaymentDetails>`.
- Settlement: `PaymentStatus::Succeeded` on `PaymentDetails`. Outbound `PaymentSuccessful` event carries `payment_preimage`; inbound state is queryable post-event via the payment store.
- ldk-node recently added support for **registering and claiming custom payment hashes generated outside LDK Node** — directly relevant if the mint maintains custom invoice/quote semantics.

## Implementation traps

- **desc_hash binding** is a security default — without it, anyone who knows a payment_hash can probe the verify URL for unrelated invoices.
- **Preimage-timing race**: window between Lightning settlement and the LDK event-handler updating local DB. Read settlement from the same store the event handler writes (post-event), not from in-flight HTLC state.
- **Preimage MUST be null pre-settlement** (spec contract).
- Spec doesn't mandate path layout — `/verify/{desc_hash}/{pay_hash}` is a convention; any opaque path works, but the desc_hash-binding pattern is a strong default.

## Wallet support

LUD-21 is called by **Alby** and **Phoenix** LNURL-pay flows — implementing verify gates whether those wallets confirm settlement on the payer side.

## Relevance to e#

The route shape and desc_hash-binding check are directly portable. The ldk-node side maps cleanly via `Bolt11Payment::payment()` + the post-event store.
