---
title: "LUD-01 bech32 LNURL encoding + LUD project index"
source: "https://github.com/lnurl/luds/blob/luds/01.md"
type: articles
ingested: 2026-05-28
tags: [lnurl, lud-01, bech32, community-spec, lud-index]
summary: "LUD-01 defines the bech32 'lnurl' encoding of an HTTPS URL plus the 'tag' dispatch that distinguishes payRequest from withdrawRequest/channelRequest/login. The LUD suite is a community spec, not a BOLT."
credibility: high
secondary_source: "https://github.com/lnurl/luds"
---

# LUD-01 — bech32 LNURL encoding + LUD index

## Key findings

- **LNURL = bech32-encoded URL** with HRP `lnurl`. Clearnet → HTTPS URL; onion → HTTP URL. Case-insensitive (not mixed-case); SHOULD be uppercase in QR codes for denser encoding.
- **Tag dispatch**: after decode, if the URL has a `tag` query param, that determines the action (LUD-01 routing). Otherwise the wallet performs the GET and reads `tag` from the response JSON. Known tags: `"payRequest"` (LUD-06), `"withdrawRequest"` (LUD-03), `"channelRequest"`, `"login"`.
- **Status**: LNURL is a **community spec, not a BOLT** — 21+ optional, modular LUD documents hosted at `github.com/lnurl/luds`. Adoption is grassroots: "50+ wallets and 100+ services."
- **Pay-related LUD landscape**: 06 (base payRequest), 09/10 (success actions, AES variant), 11 (disposable/storable), 12 (comments), 16 (Lightning Address), 18 (payerData), 21 (payment verification).

## Relevance to e#

The mint will use the **Lightning Address (LUD-16)** form externally — no bech32 LNURL involved on the payer side. The bech32 form is mostly used for static QR signage, which is not e#'s case. The LUD index frames which extensions are worth selectively supporting.
