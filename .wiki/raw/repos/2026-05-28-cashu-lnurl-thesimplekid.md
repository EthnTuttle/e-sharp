---
title: "cashu-lnurl (thesimplekid) — LNURL → Cashu bridge in Rust"
source: "https://github.com/thesimplekid/cashu-lnurl"
type: repos
ingested: 2026-05-28
tags: [rust, cashu, lnurl, bridge, nostr, cdk, architecture, cln]
summary: "Standalone Rust LNURL service that intercepts payments to a Lightning Address, generates an invoice via CLN-RPC, mints Cashu tokens, and DMs them over Nostr. Validates that CDK has no built-in LNURL — it must be a separate HTTP layer."
credibility: high
---

# cashu-lnurl (thesimplekid)

Concrete Rust precedent that bridges LNURL → Cashu. Less applicable to e# directly (Nostr-DM delivery, not what e# needs), but architecturally informative.

## Key findings

- **Architecture**: standalone Rust server that intercepts payments to a Lightning Address, generates an invoice via the configured Lightning node (uses **CLN-RPC**), then mints Cashu tokens at the user's preferred mint and DMs them over Nostr.
- **Confirms LNURL is implemented as a separate HTTP layer, not inside CDK**. CDK has no built-in LNURL support — Cashu mint quotes (NUT-04/05) are BOLT11 at the protocol level, but the LNURL `.well-known/lnurlp` indirection is out of scope for CDK.
- The CLN-RPC path is used **because Cashu mint-quote APIs don't support setting a description_hash** — to be LNURL-compliant (and zap-compliant) you need to control the invoice description_hash, which requires direct Lightning-node access.
- Trust model: the LNURL service trusts the mint and briefly holds the token before DM delivery.

## Relevance to e#

The big architectural takeaway: **call `cdk-ldk-node` directly for the invoice, not the CDK mint-quote API.** The mint-quote API can't set description_hash — that constraint is exactly why this project exists. e#'s LNURL endpoint should reach into the embedded LDK node (the same way the BOLT12 offer code already does) rather than going through Cashu's NUT-04 quote machinery.
