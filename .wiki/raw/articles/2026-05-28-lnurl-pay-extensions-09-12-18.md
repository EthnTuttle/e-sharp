---
title: "LNURL-pay extensions: LUD-09 (successActions), LUD-12 (comments), LUD-18 (payerData)"
source: "https://github.com/lnurl/luds/blob/luds/09.md"
type: articles
ingested: 2026-05-28
tags: [lnurl, lud-09, lud-12, lud-18, success-action, comment, payer-data, extensions]
summary: "Three commonly-implemented LUD-06 extensions: success actions (post-pay message/url shown to payer), comments (memo field), and payerData (payer identity attribution — with a subtle description_hash modification)."
credibility: high
secondary_sources:
  - "https://github.com/lnurl/luds/blob/luds/12.md"
  - "https://github.com/lnurl/luds/blob/luds/18.md"
---

# LNURL-pay extensions (LUD-09 / LUD-12 / LUD-18)

The most commonly-implemented additive extensions on top of LUD-06.

## Key findings

### LUD-09 — successAction
- Optional object alongside `pr` in the callback response.
- Tag types: `message` (≤144 char user-visible string), `url` (description + URL, **domain MUST match callback domain**), `aes` (LUD-10 extension).
- Wallets MUST reject the payment if they don't recognize the tag — prevents silent loss of post-pay info.

### LUD-12 — commentAllowed
- Service advertises support by adding `"commentAllowed": <max_chars>` to the initial payRequest JSON (treat absent as 0).
- Wallet appends `&comment=<string>` to the callback URL.
- Effective max bounded by ~2000-char URL limit minus other params.

### LUD-18 — payerData
- Service signals support by adding a `payerData` descriptor listing accepted identity kinds: `name`, `pubkey` (hex secp256k1), `identifier`, `email`, `auth` (with `k1` challenge for signMessage-style auth). Each has a `mandatory: bool`.
- Wallet sends `&payerdata=<url-encoded JSON>` containing only the requested fields (all mandatory ones).
- **Critical hash modification**: when payerData is sent, the service MUST append the (URL-decoded) payerdata JSON to the metadata string **before** computing `sha256` for the BOLT11 `description_hash`. Wallet performs identical computation to verify. **Breaks naive LUD-06 implementations if not handled.**

## Relevance to e#

- **LUD-12 (comment)** is the highest-value extension to support: gives the upstream pool a memo field to tag each funding payment (e.g. which payout cycle / which miner cohort it relates to).
- **LUD-09 successAction `message`** is cheap and useful: e# can return e.g. a melt status or payment-acknowledgement note.
- **LUD-18 (payerData)** is relevant if e# wants payer attribution from pools (e.g. pool pubkey-bound payments), but the description_hash concatenation rule is a subtle gotcha — defer unless a specific upstream requires it.
