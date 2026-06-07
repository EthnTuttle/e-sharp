---
title: "NUT-21/22: Clear and Blind Authentication for Cashu Mints"
source: https://github.com/cashubtc/nuts/blob/main/21.md + https://github.com/cashubtc/nuts/blob/main/22.md
type: article
tags: [cashu, nut-21, nut-22, authentication, rate-limiting, blind-auth, privacy, DoS-protection]
created: 2026-06-05
summary: "Canonical Cashu protocol specifications for mint access control. NUT-21 provides OAuth 2.0/OIDC clear authentication (breaks privacy, gates BAT issuance). NUT-22 introduces Blind Authentication Tokens — single-use ecash tokens consumed per request, enabling cryptographic rate limiting without identity tracking."
confidence: high
---

# NUT-21/22: Clear and Blind Authentication for Cashu Mints

## NUT-21: Clear Authentication

OAuth 2.0/OIDC-based authentication. The mint acts as an OAuth resource server validating JWTs.

**Key properties:**
- JWT `sub` field identifies users — explicitly enables per-user rate limiting
- "This authentication scheme breaks the user's privacy as the CAT contains user information" (spec language)
- Recommended ONLY for the BAT minting endpoint (`/v1/mint/quote/bat`) — minimizes privacy loss
- Mint advertises `openid_discovery` URL and `required_auth_methods` in `/v1/info`

**Rate limiting via NUT-21:**
- The `sub` identifier "can, for example, be used to rate limit the user"
- Per-user tracking is straightforward but destroys anonymity
- Appropriate for: gating initial access, limiting BAT issuance rate

## NUT-22: Blind Authentication

Single-use blind authentication tokens (BATs) function as anonymous access credentials.

**Architecture:**
1. User authenticates via NUT-21 (clear auth) → obtains CAT
2. User presents CAT to mint BATs at `/v1/mint/quote/bat` endpoint
3. BATs are blinded ecash tokens (unit: `auth`, amount: 1) — unlinkable to CAT after issuance
4. Each protected request consumes one BAT (added to spent-BAT database)
5. Spent BATs prevent replay; tokens remain available if request fails

**Rate limiting properties:**
- `bat_max_mint` parameter caps tokens obtainable per request
- Error code 31004: "BAT mint rate limit exceeded"
- Natural per-request throttle: users must re-authenticate to get more BATs
- Anonymity preserved within the set of all BAT holders

**Endpoint protection:**
- Mints advertise `MintBlindAuthSetting` with method+path patterns
- Wallets must prefix-match only (no regex on untrusted input for safety)
- Per-endpoint granularity: expensive operations (swap, mint, melt) protected; info/keys may remain open

**Security requirements:**
- NUT-12 DLEQ proofs mandatory — prevents pinning attacks on compromised BATs
- DLEQ explicitly excluded from request headers to protect privacy
- Spent BAT database must persist — itself a resource that grows linearly

## Privacy-Rate-Limiting Tradeoff

The fundamental tension acknowledged in the specs:
- NUT-21 alone: effective rate limiting, zero privacy
- NUT-22 alone: privacy preserved, but rate limiting is per-BAT-batch not per-user
- Combined: privacy within the anonymity set, rate limiting at BAT issuance (NUT-21 layer)

An attacker with valid OAuth credentials can obtain BATs up to `bat_max_mint` per authentication cycle. The mint controls the issuance rate, not the usage rate (once BATs are held, they can be spent at any speed).

## Applicability to ehash-mint

For a mining pool mint:
- Miners are already authenticated via Sv2 Noise protocol — could serve as the NUT-21 identity layer
- BATs could gate expensive operations (melt quotes, swaps) while keeping share submission (Sv2) on its own auth channel
- The spent-BAT database adds operational complexity — must be backed up, garbage-collected on keyset rotation

## CDK Implementation Status

- `crates/cdk-axum/src/auth.rs` has `AuthHeader` extraction for both Clear-auth and Blind-auth headers
- NUT-21/22 always compiled since CDK v0.13.0 (no longer optional feature flag)
- v0.16.0 fixed NUT-22 auth token padding for compatibility
