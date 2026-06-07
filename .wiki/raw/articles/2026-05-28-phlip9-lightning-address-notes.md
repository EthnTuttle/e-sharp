---
title: "Lightning Address engineering notes (phlip9)"
source: "https://phlip9.com/notes/btc-ln/lightning%20address/"
type: articles
ingested: 2026-05-28
tags: [lightning-address, lnurl-pay, engineering-checklist, cors, https, description-hash]
summary: "Concise engineering checklist for hosting a Lightning Address: two-step flow, description_hash verification, CORS, HTTPS, error-response paths. The most usable practitioner reference."
credibility: medium
---

# Lightning Address engineering notes (phlip9)

Independent engineer's notes — concrete and accurate.

## Key findings

- Two-step flow explicitly: (1) `GET .well-known/lnurlp/{username}` returns metadata/payRequest; (2) `GET <callback>?amount=<msats>` returns `{ pr: <bolt11>, routes: [] }`.
- Realistic example response includes optional `commentAllowed: 200` (LUD-12) — useful as a memo for the pool→mint payment.
- Security invariant: payer client MUST check **BOLT11 `description_hash == sha256(metadata)`**.
- **Infrastructure requirements stated plainly**:
  - CORS headers required (browser wallets)
  - HTTPS with public WebPKI cert (clearnet)
  - Callback URL must be public-internet-reachable
  - Handle untrusted clients safely
- Error response path documented (so the mint can reject unknown usernames cleanly).

## Relevance to e#

Best operational checklist for what hosting a Lightning Address actually demands. The CORS/HTTPS/public-reachability requirements fit naturally next to the existing Cashu HTTP API and can ride the same Caddy/nginx reverse proxy (see [[reverse-proxy-and-network-exposure]] from the deployment wiki).
