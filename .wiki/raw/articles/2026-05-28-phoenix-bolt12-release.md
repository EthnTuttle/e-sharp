---
title: "Phoenix v2.3.1 / phoenixd v0.2.0 adds BOLT12 offers"
source: "https://www.nobsbitcoin.com/phoenix-wallet-v2-3-1-phoenixd-v0-2-0/"
type: articles
ingested: 2026-05-28
tags: [phoenix, bolt12, adoption, wallets, lightning, default-bolt11]
summary: "Phoenix added reusable, non-expiring BOLT12 offers — confirming offers as the BOLT11-replacement reusable primitive. Phoenix still defaults to BOLT11 'because BOLT12 is not yet well supported.'"
credibility: medium
---

# Phoenix BOLT12 release coverage

Primary coverage of a leading self-custodial LN wallet adding BOLT12.

## Key findings

- Phoenix added **reusable, non-expiring BOLT12 offers** and a 64-char message field with offer payments.
- Phoenix **defaults to displaying BOLT11**, not BOLT12, because "BOLT12 is not yet well supported" — direct evidence from a leading wallet vendor that ecosystem adoption is still incomplete.
- Background-receive depends on Google FCM; Tor and GrapheneOS have limitations — practical reliability caveat for production receivers relying on BOLT12-only.

## Relevance to e#

Concrete proof point that **even pro-BOLT12 wallets concede LNURL is still dominant in the wild** — supports the "support both rails" decision rather than relying on BOLT12 only. The Phoenix BOLT11-default also means many Phoenix users sending to e# would still be pushing via LNURL-pay → BOLT11 even though Phoenix can do BOLT12.
