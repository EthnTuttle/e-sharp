---
title: "LUD-03 — withdrawRequest (LNURL-withdraw pull model)"
source: "https://github.com/lnurl/luds/blob/luds/03.md"
type: articles
ingested: 2026-05-28
tags: [lnurl, lud-03, lnurl-withdraw, pull-model, k1-bearer, security]
summary: "LUD-03 LNURL-withdraw: a service exposes an endpoint; a wallet pulls funds by supplying a BOLT11 invoice. The k1 nonce is bearer authorization — whoever holds the URL can withdraw."
credibility: high
---

# LUD-03 — withdrawRequest (LNURL-withdraw)

## Key findings

- **Service returns JSON**: `tag: "withdrawRequest"`, `callback`, `k1` (ephemeral nonce), `defaultDescription`, `minWithdrawable`, `maxWithdrawable` — amounts in **millisatoshis**.
- **Flow**: wallet decodes LNURL → GETs metadata → constructs a BOLT11 invoice ≤ `maxWithdrawable` → GETs `callback?k1=…&pr=<invoice>` → service responds `{"status":"OK"}` and pays the invoice asynchronously.
- **Errors**: `{"status":"ERROR","reason":"…"}`.
- **Security model**: "service will withdraw funds to anyone who can provide a valid ephemeral k1" — the LNURL itself is **bearer authorization**. The spec recommends LNURL-auth or email gating before exposing the withdraw LNURL.
- Unlike LUD-06, there is **no description_hash binding** — withdraw does not require it.

## Relevance to e#

The pull model fits "pool pays sub-pool" only if the pool is willing to act as the pulling wallet — **no major pool does this today**. LUD-03 is more naturally relevant if e# ever exposes a withdraw endpoint for miners to claim payouts (mint → miner). The **k1-as-bearer-token** property means any withdraw URL distribution must be authenticated.
