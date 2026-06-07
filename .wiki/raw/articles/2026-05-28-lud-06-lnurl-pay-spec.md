---
title: "LUD-06 — payRequest base spec (LNURL-pay)"
source: "https://github.com/lnurl/luds/blob/luds/06.md"
type: articles
ingested: 2026-05-28
tags: [lnurl, lud-06, payrequest, lightning, bolt11, description-hash, spec]
summary: "Canonical LNURL-pay wire format: two-step GET → callback flow that yields a fresh BOLT11 invoice whose description_hash is bound to sha256(metadata). The load-bearing spec for any LNURL-pay receiver."
credibility: high
---

# LUD-06 — payRequest base spec

The base LNURL-pay specification. Corroborated by two agents.

## Key findings

- **Initial GET → JSON**: `{callback: string, maxSendable: u64 (msat), minSendable: u64 (msat), metadata: string, tag: "payRequest"}`. Errors: `{status:"ERROR", reason:string}`.
- **`metadata`** is a JSON-stringified array of `[mimetype, content]` tuples. Required: `["text/plain", desc]`. Optional: `["text/long-desc", desc]`, `["image/png;base64", ...]`, `["image/jpeg;base64", ...]` (≤100KB). "The array is only allowed to contain arrays."
- **Callback GET**: `<callback>?amount=<millisatoshis>` (`&` if callback already has query params). Response: `{pr: "<bolt11>", routes: []}` (`routes` is vestigial).
- **Description-hash binding (load-bearing)**: the service MUST set the BOLT11 `h` (description_hash) tag to **`sha256(utf8(metadata_string))`** — byte-identical to what was returned. Wallet MUST verify this hash AND that the invoice amount equals the requested amount. This prevents invoice substitution by a MITM at the LNURL endpoint.
- Amounts are in **millisatoshis** — easy off-by-1000 trap.

## Relevance to e#

This is the wire contract the LNURL-pay endpoint of `ehash-mint` must match exactly. The mint already produces BOLT11 invoices via `cdk-ldk-node`; LNURL-pay only requires building the JSON descriptor and binding the description_hash on the callback's invoice generation — no new payment primitive.
