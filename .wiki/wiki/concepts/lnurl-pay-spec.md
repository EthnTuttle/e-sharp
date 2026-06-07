---
title: "LNURL-pay (LUD-06) wire format & description-hash binding"
category: concept
sources:
  - raw/articles/2026-05-28-lud-06-lnurl-pay-spec.md
  - raw/articles/2026-05-28-lud-01-bech32-and-lud-index.md
  - raw/articles/2026-05-28-phlip9-lightning-address-notes.md
created: 2026-05-28
updated: 2026-05-28
tags: [lnurl, lud-06, payrequest, bolt11, description-hash, spec]
aliases: [lnurl-pay, lud-06, payRequest]
confidence: high
volatility: cold
verified: 2026-05-28
summary: "LNURL-pay is a two-step HTTP exchange that turns a static endpoint into a dynamic BOLT11-invoice factory. The load-bearing security property is the description_hash binding: the returned invoice's h-tag must equal sha256(metadata_string)."
---

# LNURL-pay (LUD-06) wire format & description-hash binding

> LNURL-pay (LUD-06) is the base spec underneath both raw LNURL and [[lightning-address|Lightning Address]] ([Lightning Address](../concepts/lightning-address.md)). It is a community spec, not a BOLT — but every LNURL-pay receiver implements the same two-stage HTTP contract.

## The two-step flow

1. **GET** the LNURL endpoint (or `.well-known/lnurlp/<user>` for a Lightning Address) → JSON:
   ```json
   {
     "callback":     "<URL>",
     "maxSendable":  <u64 msat>,
     "minSendable":  <u64 msat>,
     "metadata":     "<JSON-stringified array>",
     "tag":          "payRequest"
   }
   ```
   `metadata` is a JSON array of `[mimetype, content]` tuples, serialized **as a raw string** — the byte form is what gets hashed. Required: `["text/plain", desc]`. Optional: `["text/long-desc", ...]`, `["image/png;base64", ...]`, `["image/jpeg;base64", ...]`. For Lightning Address, metadata MUST also include `["text/identifier", "user@domain"]`.

2. **Callback GET** `<callback>?amount=<millisatoshis>` (use `&` if callback already has query params) → JSON:
   ```json
   { "pr": "<bolt11 invoice>", "routes": [] }
   ```
   `routes` is vestigial. Errors are `{"status":"ERROR","reason":"..."}`.

## The description-hash binding (load-bearing)

The receiver MUST set the BOLT11 invoice's `h` (description_hash) tag to **`sha256(utf8(metadata_string))`** — byte-identical to what the descriptor returned. The payer's wallet MUST verify (a) `description_hash == sha256(metadata)` and (b) invoice amount equals requested amount.

This binding is what makes LNURL-pay safe over an untrusted HTTPS path: a MITM at the well-known endpoint cannot substitute their own BOLT11 invoice without changing the metadata, and changing the metadata breaks the wallet's verification. **Get this hash wrong and every compliant wallet will refuse the payment.**

## Common implementation traps

- **Millisatoshi vs satoshi**: `minSendable`/`maxSendable` and the callback `amount` parameter are msat — easy off-by-1000.
- **Metadata byte-identity**: the bytes hashed must be byte-identical to what you sent in the JSON response (any whitespace re-serialization breaks the hash).
- **CORS + HTTPS**: browser wallets refuse without proper CORS headers; clearnet requires a valid WebPKI cert.
- **payerData hash modification**: if you add LUD-18 payerData support, the hashed string changes — see [[lnurl-extensions-and-pitfalls|LNURL Extensions & Pitfalls]] ([LNURL Extensions & Pitfalls](../concepts/lnurl-extensions-and-pitfalls.md)).

## Where LNURL fits

LNURL is a community spec hosted at `github.com/lnurl/luds`, **not a BOLT**. There is no formal versioning beyond LUD numbers; compatibility is feature-bit-style (presence/absence of JSON fields). Known tags: `"payRequest"` (LUD-06), `"withdrawRequest"` (LUD-03), `"channelRequest"`, `"login"`. LNURL-pay does not introduce a new payment primitive — the final deliverable is just a BOLT11 invoice.

## See Also

- [[lightning-address|Lightning Address (LUD-16)]] ([Lightning Address (LUD-16)](../concepts/lightning-address.md)) — the ergonomic `user@domain` form layered on this spec
- [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md)) — turning this contract into code on top of ldk-node
- [[lnurl-extensions-and-pitfalls|LNURL Extensions & Pitfalls]] ([LNURL Extensions & Pitfalls](../concepts/lnurl-extensions-and-pitfalls.md)) — successAction, comment, payerData, LNURL-withdraw, common mistakes
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [LUD-06 — payRequest base spec](../../raw/articles/2026-05-28-lud-06-lnurl-pay-spec.md) — wire format, description_hash binding
- [LUD-01 bech32 & LUD index](../../raw/articles/2026-05-28-lud-01-bech32-and-lud-index.md) — encoding + tag dispatch + community-spec status
- [phlip9 Lightning Address notes](../../raw/articles/2026-05-28-phlip9-lightning-address-notes.md) — practitioner checklist (CORS, HTTPS, hash verification)
