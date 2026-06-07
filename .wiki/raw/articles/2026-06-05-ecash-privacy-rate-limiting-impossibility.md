---
title: "The Privacy-Rate-Limiting Impossibility in Anonymous Ecash"
source: https://arxiv.org/html/2505.21008v2
type: article
tags: [ecash, privacy, rate-limiting, impossibility, tradeoff, anonymous-credentials, trust-model, DoS]
created: 2026-06-05
summary: "Academic survey establishing the fundamental trilemma: blind signature ecash cannot simultaneously achieve sender anonymity, abuse prevention, and scalability. The spent-token database grows linearly and itself becomes a DoS surface. Rate limiting necessarily reveals usage patterns that compromise anonymity."
confidence: high
---

# The Privacy-Rate-Limiting Impossibility in Anonymous Ecash

## The Fundamental Trilemma

Traditional blind signature ecash cannot simultaneously achieve:
1. **Sender anonymity** — the mint cannot link tokens to issuance events
2. **Abuse prevention** — the mint cannot identify or rate-limit abusers
3. **Scalability** — the spent-token database grows linearly forever

Any two can be achieved; all three cannot. This is structural, not an implementation gap.

## Why Proxy-Layer Rate Limiting is Insufficient

IP-based rate limiting (reverse proxy) provides:
- Protection against naive flooding from single IPs
- Zero protection against distributed attacks (Tor, VPNs, botnets)
- False positives against legitimate users behind NATs or corporate proxies
- No correlation with economic identity (one IP ≠ one user)

For a mining pool mint specifically:
- Multiple miners may share IPs (pool operator, colocation)
- Attackers can trivially rotate IPs
- Legitimate miners with high hashrate generate proportionally more API calls

## The Spent-Token Database as DoS Surface

"The authority must hold an ever increasing list of spent tokens."

- Each token redemption adds an entry that can never be removed (until keyset rotation)
- An attacker performing many small swaps forces linear database growth
- With blind signatures, the mint cannot distinguish legitimate high-frequency users from attackers until after resources are consumed
- Even with keyset rotation epochs, the active-epoch database must accommodate all legitimate + attack traffic

## Rate Limiting Leaks Information

"Rate limiting necessarily reveals usage patterns that compromise anonymity — users performing many transactions become distinguishable from infrequent users."

Specific leaks:
- The existence of rate-limit enforcement signals monitoring occurs
- Hitting limits creates a distinguishing event (user learns they are being tracked)
- Differential rate limiting creates user classes (heavy vs light users)
- "Anonymity budget" controls leak information about aggregate usage

## Third-Generation Systems Accept the Tradeoff

Modern systems (including Cashu NUT-21/22) explicitly embrace:
- **Revocable anonymity**: users are anonymous to the service but identifiable to an attester
- **Layered privacy**: full anonymity for most operations, identity revealed only at authentication boundaries
- **Temporal separation**: identity known at token issuance, anonymous at token spend

This inverts first-generation Chaumian assumptions where the mint was the ONLY party and anonymity was absolute.

## Implications for ehash-mint

The mining pool context has a unique advantage: **miners are already authenticated via Sv2 Noise protocol**. This means:

1. The Sv2 channel provides a natural identity layer (analogous to NUT-21's OAuth)
2. Share submission is already rate-limited by difficulty (proof-of-work IS the rate limit)
3. The HTTP Cashu API is the only endpoint needing external rate limiting
4. The anonymity set is bounded (pool members only, not the general public)

The impossibility is less severe in a closed-loop system where:
- All token issuance goes to authenticated miners (not arbitrary public)
- The economic value of each token is anchored to real hashrate
- The redemption population is the same as the issuance population

But the spent-token database growth and keyset rotation epoch management remain real operational concerns.
