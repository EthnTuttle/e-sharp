---
title: "LUD-16 — Lightning Address (user@domain → LNURL-pay)"
source: "https://github.com/lnurl/luds/blob/luds/16.md"
type: articles
ingested: 2026-05-28
tags: [lnurl, lud-16, lightning-address, well-known, user-domain]
summary: "Lightning Address is purely a convention: user@domain resolves to https://domain/.well-known/lnurlp/<user>, returning an LNURL-pay payRequest. No bech32 encoding, no separate protocol — just the well-known mapping."
credibility: high
---

# LUD-16 — Lightning Address

Spec for the human-readable identifier form. Corroborated by two agents.

## Key findings

- **Format**: `<username>@<domain>`. Username charset is strict: `a-z0-9-_.` lowercase only — stricter than RFC 5321 email. Optional `+tag` suffix (`user+tag@domain` → `.well-known/lnurlp/user+tag`; service SHOULD strip the tag).
- **Resolution**: clearnet wallet does `GET https://<domain>/.well-known/lnurlp/<username>`; onion uses `http://`.
- **Response MUST be the same as LUD-06 step 3** — i.e. a standard LNURL-pay `payRequest` JSON. Lightning Address is literally LNURL-pay behind a well-known URL.
- **No bech32 LNURL encoding involved** — Lightning Address is purely an identifier-to-URL convention layered on top of LUD-06.
- **Metadata MUST include** either `["text/identifier", "user@site.com"]` or `["text/email", "user@site.com"]` so the receiver's identity is bound into the description_hash.
- **CORS + HTTPS** required for browser-wallet interoperability (per implementations / phlip9 notes).

## Relevance to e#

This is the ergonomic identifier the mint exposes to upstream pools — e.g. `mint@ehash.example`. Implementing it on top of LUD-06 is trivial once the payRequest endpoint exists: just serve the same JSON at `/.well-known/lnurlp/<name>` with the identifier baked into metadata. Confirmed format Braiins uses to push payouts.
