---
title: "Bitcoin Optech — Offers (BOLT12) topic"
source: "https://bitcoinops.org/en/topics/offers/"
type: articles
ingested: 2026-05-28
tags: [bolt12, offers, lightning, bolts, spec-status, ldk, cln, eclair]
summary: "Authoritative status of BOLT12: spec merged October 2024, Core Lightning enabled offers by default November 2024, LDK and Eclair support since 2023. Notes a 2024 proposal for Lightning-Address-compatible-with-offers."
credibility: high
---

# Bitcoin Optech — Offers (BOLT12) topic

Highest-trust source for BOLT12 spec status and dates.

## Key findings

- **BOLT12 specification merged into BOLTs October 2024**; **Core Lightning enabled offers by default November 2024** — the canonical "BOLT12 is no longer experimental" milestones.
- **LDK and Eclair added BOLT12 payment support in 2023.**
- BOLT12's interactive node-to-node negotiation enables features impossible with BOLT11: recurring payments, currency-pegged invoices that re-quote, dynamic merchant terms.
- Notes a 2024 proposal for a **Lightning-Address-compatible-with-offers** protocol — evidence the ecosystem expects offer+address hybrids rather than exclusive replacement.

## Relevance to e#

Confirms e#'s existing BOLT12 offer (via `cdk-ldk-node`) sits on a now-standardized, default-enabled protocol — not a future bet. Combined with the wider adoption gap (only OCEAN pays out via BOLT12 among mining pools), this anchors the "support both rails" decision rather than a "BOLT12-only" or "LNURL-only" stance.
