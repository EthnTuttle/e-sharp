---
title: "NUT-24: HTTP 402 Payment Required — Economic DoS Prevention"
source: https://github.com/cashubtc/nuts/blob/main/24.md
type: article
tags: [cashu, nut-24, http-402, payment-gating, DoS-prevention, economic-rate-limiting, ecash]
created: 2026-06-05
summary: "Cashu NUT-24 standardizes HTTP 402 payment gating using X-Cashu headers. Servers respond with payment requirements; clients pay with ecash tokens inline. Raises the economic cost of automated abuse. Leverages ecash's instant-finality property for zero-latency verification."
confidence: medium
---

# NUT-24: HTTP 402 Payment Required

## Concept

Economic DoS prevention: require ecash payment to access expensive resources. Unlike rate limiting (which restricts quantity), payment gating raises the economic cost of each request.

## Protocol Flow

1. Client sends request to protected endpoint
2. Server responds with HTTP 402 + `X-Cashu` header containing payment requirements
3. Requirements specify: amount, unit, accepted mints, optional P2PK locking conditions
4. Client includes ecash token in retry request header
5. Server validates token instantly (no confirmation delay — "the token is the money")
6. If valid, server processes the request and the token is spent

## Properties

- **Zero-latency verification**: ecash tokens are bearer instruments with instant finality
- **No account needed**: anonymous payment, no registration required
- **Reuses NUT-18**: payment request structures for consistency
- **Mint-agnostic**: server can accept tokens from any trusted mint list

## As DoS Prevention

Strengths:
- Economic cost per request makes automated flooding expensive
- No identity required — preserves anonymity while adding friction
- Cost scales with abuse (legitimate users pay once; attackers pay per request)
- Works even behind Tor/VPNs (IP doesn't matter, payment does)

Weaknesses:
- Only works if the payment amount is non-trivial relative to attacker's budget
- Requires clients to hold ecash (bootstrap problem for new users)
- Adds latency for the 402→retry flow on first request
- Doesn't prevent well-funded attackers (just raises cost)

## Applicability to ehash-mint

For a mining pool mint, NUT-24 is likely overkill for most endpoints because:
- Miners already have ecash (it's how they're paid)
- But requiring payment to CHECK balance or SWAP tokens creates friction
- More appropriate for: public info endpoints that don't need to be free

Better fit: use NUT-22 (blind auth) for access control and reserve NUT-24 for genuinely expensive operations that serve external (non-miner) clients, if any.
