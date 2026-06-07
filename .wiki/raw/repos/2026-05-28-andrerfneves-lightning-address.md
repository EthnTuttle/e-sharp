---
title: "andrerfneves/lightning-address — reference repo & compatibility matrix"
source: "https://github.com/andrerfneves/lightning-address"
type: repos
ingested: 2026-05-28
tags: [lightning-address, reference, compatibility, lnbits, btcpay, bridge-servers, cors]
summary: "Reference implementation index curated by the Lightning Address creator. Confirms the endpoint contract, the CORS/HTTPS requirement, and lists 40+ wallet implementations as the canonical compatibility matrix."
credibility: high
---

# andrerfneves/lightning-address

Authoritative cross-reference for the Lightning Address ecosystem.

## Key findings

- Confirms endpoint contract `.well-known/lnurlp/<username>` returning `payRequest` with `callback`, `tag`, `metadata`, `minSendable`, `maxSendable`.
- States **HTTPS and CORS are mandatory** for wallet interoperability — browsers refuse without proper CORS headers.
- Lists **40+ wallet implementations** with varying send/receive capability — the canonical compatibility matrix.
- Documents **two self-hosting paths**:
  - **Bridge servers** (plug-n-play for nodes lacking HTTP/LNURL infrastructure)
  - **Full implementations** (LNbits, BTCPay)

## Relevance to e#

The compatibility matrix tells e# which wallets the upstream pool operator is likely using and supporting. The bridge-server path is the operational fallback if e# wants to ship LNURL support quickly without integrating the HTTP layer into `ehash-mint` itself — front the mint's LDK node with LNbits/BTCPay temporarily.
