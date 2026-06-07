---
title: "BOLT12 and LNURL: What is the Future for Bitcoin's Lightning Network? (Bitcoin Magazine)"
source: "https://bitcoinmagazine.com/technical/bolt12-lnurl-and-bitcoin-lightning"
type: articles
ingested: 2026-05-28
tags: [bolt12, lnurl, lightning, comparison, dns-centralization, onion-messages]
summary: "Canonical framing of BOLT12 vs LNURL. BOLT12 = native LN, no web server; LNURL = HTTPS server + DNS dependency. Coexisting, not competing — BOLT12 for individuals, LNURL for businesses."
credibility: medium
---

# BOLT12 and LNURL: futures (Bitcoin Magazine)

Widely-cited framing of the design trade-offs. Corroborated by two agents.

## Key findings

- **LNURL infrastructure burden**: "requires running more infrastructure: a domain name, a TLS certificate and the expertise to manage these things" — burdensome for end users.
- **BOLT12 achieves the same UX without a web server** — onion messages between nodes carry invoice requests end-to-end-encrypted.
- **DNS centralization risk for LNURL**: "a domain is not something that can ever be truly controlled by the owner" — a registrar/CA can revoke or hijack.
- **Framing as coexistence, not replacement**: BOLT12 will fit personal/home/self-custody users; LNURL will persist for businesses and web-integrated services that already run HTTPS infrastructure.
- Concedes "LNURL works just fine, and is already very widely adopted."

## Relevance to e#

This is the canonical citation for the BOLT12-vs-LNURL framing. Important for e#: the criticism is about *user class*, not technical failure. For a mint (server-side anyway, with HTTPS infra for the Cashu API), the LNURL criticisms largely don't bite — making LNURL an acceptable second rail alongside BOLT12.
