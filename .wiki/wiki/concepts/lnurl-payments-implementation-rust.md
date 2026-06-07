---
title: "LNURL-pay Implementation in Rust (over ldk-node)"
category: concept
sources:
  - raw/repos/2026-05-28-benthecarman-lnurl-server.md
  - raw/repos/2026-05-28-lnurl-rs-crate.md
  - raw/repos/2026-05-28-ldk-node-bolt11payment.md
  - raw/repos/2026-05-28-cashu-lnurl-thesimplekid.md
created: 2026-05-28
updated: 2026-05-28
tags: [rust, lnurl-rs, ldk-node, axum, implementation, description-hash, cdk]
aliases: [ehash lnurl impl, lnurl rust, lnurl over ldk]
confidence: high
volatility: warm
verified: 2026-05-28
summary: "Concrete Rust recipe for an LNURL-pay / Lightning Address endpoint on top of ehash-mint's existing cdk-ldk-node node. Use lnurl-rs for the wire types and Bolt11Payment::receive with Bolt11InvoiceDescription::Hash for the description_hash binding. CDK has no built-in LNURL — must be a separate HTTP layer."
---

# LNURL-pay Implementation in Rust (over ldk-node)

> The mint already calls `cdk_ldk_node`'s `bolt12_payment().receive_variable_amount(...)` to expose a reusable BOLT12 offer. Adding LNURL-pay is the same reach into the embedded LDK node, but on the BOLT11 side and wrapped in a small axum HTTP layer.

## The architecture decision: HTTP layer, not CDK

[[bitcoin-lightning-mint-operations|CDK and cdk-ldk-node]] ([CDK and cdk-ldk-node](../concepts/bitcoin-lightning-mint-operations.md)) have **no built-in LNURL support**. Cashu mint quotes (NUT-04/05) are BOLT11 at the protocol level, but the LNURL `.well-known/lnurlp` indirection is out of scope for CDK. More importantly, the **Cashu mint-quote API does not let the caller set the BOLT11 `description_hash`** — and a custom description_hash is exactly what LNURL-pay compliance requires.

That constraint means: **the LNURL endpoint must reach into the embedded LDK node directly**, the same way the BOLT12 offer code already does. Not via the mint-quote API.

## The crate set

| Crate | Role |
|---|---|
| `lnurl-rs` (benthecarman) | Wire types: `PayResponse`, `Tag`, `LnURLPayInvoice`, `metadata_hash()`. Eliminates hand-rolled JSON. |
| `ldk-node` | The Lightning node already embedded via `cdk-ldk-node`. Exposes `Bolt11Payment::receive(...)`. |
| `axum` | HTTP server alongside the existing Cashu HTTP API. |
| `lightning-invoice` (transitively) | `Bolt11InvoiceDescription` enum with the `Hash` variant. |

## The recipe

1. **Add axum routes** to the mint's HTTP server:
   - `GET /.well-known/lnurlp/{name}` — build an `lnurl::pay::PayResponse` with `metadata = [["text/identifier","{name}@{domain}"],["text/plain","..."]]` (the LUD-16 identifier requirement), `min_sendable`/`max_sendable` in msat, `tag = Tag::PayRequest`. Serialize as JSON. Set CORS headers.
   - `GET /lnurlp/callback/{name}?amount=<msat>` (`comment=<...>` if LUD-12 supported) — the invoice generator.

2. **Generate the invoice** in the callback. Get the metadata hash from `lnurl-rs`:
   ```rust
   let pay_resp: PayResponse = build_pay_response(name, domain);
   let metadata_hash: [u8; 32] = pay_resp.metadata_hash();
   ```
   Then call the existing `cdk-ldk-node` node handle:
   ```rust
   let desc = Bolt11InvoiceDescription::Hash(Sha256::from_byte_array(metadata_hash));
   let invoice = node.bolt11_payment().receive(
       amount_msat,
       &desc,
       expiry_secs,
   )?;
   return Json(LnURLPayInvoice { pr: invoice.to_string(), success_action: None });
   ```
   The `Bolt11InvoiceDescription::Hash` variant is what binds the description_hash — there is no separate parameter to `receive()`.

3. **Critical: byte-identity** between the `metadata` string returned in step 1 and the bytes hashed for the invoice. `PayResponse::metadata_hash()` derives directly from the same string the crate serializes — using it (rather than re-hashing a separate copy) is the safe pattern.

4. **Do not use `receive_for_hash`** — that variant is for externally-supplied `PaymentHash` (HODL invoices). Plain `receive` is correct for LNURL-pay.

## The reference template

[`benthecarman/lnurl-server`](https://github.com/benthecarman/lnurl-server) is a ~5-file Rust LNURL-pay server (`main.rs`, `config.rs`, `routes.rs`, `db.rs`, `subscriber.rs`) using `axum 0.6` + `lnurl-rs 0.9` + `lightning-invoice`. Its backend is LND-only via `tonic_openssl_lnd`, but **only the invoice-generation call needs swapping** for the ldk-node call above. The route structure and metadata format are directly reusable.

`thesimplekid/cashu-lnurl` is the architectural precedent for LNURL → Cashu in Rust, but its delivery path is Nostr DM, not direct mint integration — it informs the "call the LN node directly, not the mint API" decision but is not a code template.

## Operational notes

- The endpoints sit alongside the Cashu HTTP API on the same listener (the mint already runs an HTTP server). The same Caddy/nginx reverse proxy terminates TLS and supplies CORS — see [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md)).
- An incoming BOLT11 payment to one of these invoices triggers the same LDK event path as a BOLT12 payment; the keyset-lifecycle code already listens for incoming payments — the only new piece is how the invoice was *requested*.
- Pin `lnurl-rs` and `ldk-node` versions explicitly; both are pre-1.0 and break API across releases.

## See Also

- [[lnurl-pay-spec|LNURL-pay (LUD-06)]] ([LNURL-pay (LUD-06)](../concepts/lnurl-pay-spec.md)) — the wire contract this code must satisfy
- [[lightning-address|Lightning Address (LUD-16)]] ([Lightning Address (LUD-16)](../concepts/lightning-address.md)) — the well-known URL the routes serve
- [[bolt12-vs-lnurl-receive-rails|BOLT12 vs LNURL Receive Rails]] ([BOLT12 vs LNURL Receive Rails](../concepts/bolt12-vs-lnurl-receive-rails.md)) — what this code adds *alongside* the existing BOLT12 offer
- [[lnurl-extensions-and-pitfalls|LNURL Extensions & Pitfalls]] ([LNURL Extensions & Pitfalls](../concepts/lnurl-extensions-and-pitfalls.md)) — LUD-12 comment, the payerData hash gotcha
- [[lud-21-payment-verification|LUD-21 Payment Verification]] ([LUD-21 Payment Verification](../concepts/lud-21-payment-verification.md)) — the callback response adds a `verify` URL here
- [[ldk-node-payment-event-glue|ldk-node Payment Event Glue]] ([ldk-node Payment Event Glue](../concepts/ldk-node-payment-event-glue.md)) — the event side that fires when the invoice is paid
- [[lightning-address-domain-and-https|Lightning Address Domain & HTTPS]] ([Lightning Address Domain & HTTPS](../concepts/lightning-address-domain-and-https.md)) — the concrete NixOS/Caddy hosting these routes
- [[bitcoin-lightning-mint-operations|Bitcoin/Lightning/Mint Operations]] ([Bitcoin/Lightning/Mint Operations](../concepts/bitcoin-lightning-mint-operations.md)) — the CDK / cdk-ldk-node stack this layers onto
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [lnurl-server (benthecarman)](../../raw/repos/2026-05-28-benthecarman-lnurl-server.md) — closest reference template
- [lnurl-rs crate](../../raw/repos/2026-05-28-lnurl-rs-crate.md) — `PayResponse`, `metadata_hash()`, wire types
- [ldk-node Bolt11Payment](../../raw/repos/2026-05-28-ldk-node-bolt11payment.md) — `receive` API + `Bolt11InvoiceDescription::Hash`
- [cashu-lnurl (thesimplekid)](../../raw/repos/2026-05-28-cashu-lnurl-thesimplekid.md) — confirms CDK has no LNURL hooks; call the LN node directly
