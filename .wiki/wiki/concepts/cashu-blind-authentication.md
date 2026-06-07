---
title: "Cashu Blind Authentication (NUT-21/22)"
category: concept
sources:
  - raw/articles/2026-06-05-nut21-nut22-clear-blind-authentication.md
  - raw/articles/2026-06-05-cloudflare-arc-private-rate-limiting.md
created: 2026-06-05
updated: 2026-06-05
tags: [cashu, authentication, NUT-21, NUT-22, blind-auth, privacy, rate-limiting, BAT]
aliases: [NUT-22, NUT-21, blind auth tokens, BAT, cashu authentication]
confidence: high
volatility: warm
verified: 2026-06-05
summary: "Cashu's two-layer authentication system: NUT-21 (OAuth/OIDC clear auth, breaks privacy, gates BAT issuance) + NUT-22 (single-use blind auth tokens consumed per request, preserving anonymity). Provides protocol-native rate limiting without IP-based heuristics. Theoretical foundation in Cloudflare's ARC/ACT anonymous credential systems."
---

# Cashu Blind Authentication (NUT-21/22)

> The Cashu protocol's native answer to the rate-limiting-vs-privacy problem. Two complementary specifications that separate identity verification from service access, enabling anonymous rate limiting via single-use blind tokens.

## Architecture

```
User ──[NUT-21: Clear Auth]──→ Mint issues BATs
  │                               │
  │ Identity known (OAuth)        │ Blind signature
  │ at issuance only              │ breaks link
  │                               ▼
  └──[NUT-22: Blind Auth]──→ BAT consumed per request
                                  │
                                  │ Mint cannot link
                                  │ BAT to identity
                                  ▼
                              Protected endpoint served
```

## NUT-21: Clear Authentication

**Purpose:** Identity verification for BAT issuance only.

- OAuth 2.0/OIDC-based: mint advertises `openid_discovery` URL
- JWT `sub` field provides per-user rate limiting at the BAT issuance layer
- "This authentication scheme breaks the user's privacy" (spec language) — hence used minimally
- Only applied to: `/v1/mint/quote/bat` endpoint

## NUT-22: Blind Authentication

**Purpose:** Anonymous access control for all protected endpoints.

- BATs are ecash tokens (unit: `auth`, amount: 1) — same blind signature mechanism as regular tokens
- Single-use: each BAT consumed on successful request, added to spent-BAT database
- `bat_max_mint` parameter caps issuance per request (configurable per mint)
- Error 31004: "BAT mint rate limit exceeded" — the rate-limit signal
- DLEQ proof (NUT-12) mandatory — prevents pinning attacks

**Rate limiting properties:**
- Natural per-request cost (one BAT per protected request)
- Rate controlled at issuance (NUT-21 layer), not at spending
- Once BATs are held, they can be spent at any speed — but supply is finite
- Re-authentication required to get more BATs

## The Privacy Guarantee

Within the system:
- Mint knows WHO got BATs (NUT-21 layer)
- Mint does NOT know WHICH request came from which user (NUT-22 layer)
- Unlinkability between issuance and spending is cryptographic (blind signature)

The anonymity set is: all users who obtained BATs in a given epoch.

## Theoretical Foundation: ARC/ACT (Cloudflare/IETF)

NUT-22 is a simplified instance of the broader anonymous credential pattern:

| Concept | ARC/ACT | NUT-22 |
|---------|---------|--------|
| Identity verification | Attester | NUT-21 OAuth |
| Credential issuance | Issuer | Mint (blind signing BATs) |
| Service access | Origin | Mint (validating BATs) |
| Token type | Multi-show with counters | Single-show |
| Rate limiting | Credit decrement | Binary (have/don't have) |

ARC offers more sophistication (multi-show tokens, credit-based penalties for suspicious behavior) but more complexity. NUT-22's single-show model is simpler and sufficient for most mints.

**IETF standardization:** RFC 9474 (architecture), 9497 (issuance), 9578 (type registry).

## Applicability to ehash-mint

The mining pool context provides a natural NUT-21 identity source: **Sv2 Noise authentication**.

Proposed architecture:
1. Miner authenticates via Sv2 Noise protocol (already required for share submission)
2. Sv2 session → qualifies miner for BAT issuance (NUT-21 equivalent)
3. Miner uses BATs for HTTP API operations (swap, melt, check)
4. Mint cannot link specific swap/melt to specific miner

**Advantages over pure IP rate limiting:**
- Works regardless of IP/VPN/Tor
- Rate limit tied to actual pool membership, not network address
- Privacy preserved between issuance and spending

**Implementation requirements:**
- CDK already has `cdk-axum/src/auth.rs` with header extraction
- Need: OAuth/OIDC provider (or custom integration bridging Sv2 auth → BAT issuance)
- Need: spent-BAT database (can share CDK's proof storage with separate table)
- Need: BAT garbage collection aligned with keyset rotation epochs

## Limitations

1. An attacker with valid credentials can still burst-spend BATs (rate limit is on ISSUANCE, not spending)
2. Spent-BAT database grows linearly until garbage collected
3. Adds request latency (header validation + DB lookup per request)
4. Bootstrap problem: first-time miners need BATs before they can interact with the mint

## See Also

- [[ecash-mint-dos-threat-model|Ecash Mint DoS Threat Model]] ([Ecash Mint DoS Threat Model](../concepts/ecash-mint-dos-threat-model.md)) — where this fits in defense-in-depth
- [[ecash-mint-rate-limiting-implementation|Ecash Mint Rate Limiting Implementation]] ([Ecash Mint Rate Limiting Implementation](../concepts/ecash-mint-rate-limiting-implementation.md)) — the simpler IP-based complement
- [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md)) — network boundary

## Sources

- [NUT-21/22 Specifications](../../raw/articles/2026-06-05-nut21-nut22-clear-blind-authentication.md) — canonical specs
- [Cloudflare ARC/ACT](../../raw/articles/2026-06-05-cloudflare-arc-private-rate-limiting.md) — theoretical foundation
