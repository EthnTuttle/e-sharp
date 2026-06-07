---
title: "Anonymous Credentials for Private Rate-Limiting (Cloudflare/IETF)"
source: https://blog.cloudflare.com/private-rate-limiting/
type: article
tags: [rate-limiting, privacy, anonymous-credentials, IETF, privacy-pass, blind-signatures, ARC, ACT]
created: 2026-06-05
summary: "Cloudflare's comprehensive treatment of privacy-preserving rate limiting using blind signatures and stateful anonymous credentials. Defines ARC (Anonymous Rate-limited Credentials) and ACT (Anonymous Credit Tokens) with performance benchmarks. Under IETF Privacy Pass WG standardization (RFC 9474, 9497, 9578)."
confidence: high
---

# Anonymous Credentials for Private Rate-Limiting

## The Fundamental Problem

Rate limiting requires identity. Privacy requires anonymity. Traditional approaches force a binary choice. This work solves it with blind signatures + stateful anonymous credentials.

## Three-Party Architecture

- **Attester**: Verifies user identity (knows who you are)
- **Issuer**: Issues anonymous credentials (knows nothing about usage)
- **Origin**: Validates credentials without learning identity (knows usage pattern but not who)

Separation of concerns prevents any single party from correlating identity with behavior.

## ARC: Anonymous Rate-limited Credentials

Multi-show tokens with embedded credit counters:
- Each presentation decrements a counter via zero-knowledge range proofs
- Origin cannot link presentations from the same credential
- When credits exhausted, user must re-authenticate (rate limit achieved)
- Built on algebraic MACs + ZK proofs

**Performance**: 1.35ms issuance, 735us presentation.

## ACT: Anonymous Credit Tokens

Extension supporting suspicious-behavior-triggered credit deduction:
- Normal requests cost 0 credits
- Suspicious patterns (detected by heuristics) cost 1+ credits
- Allows burst behavior while penalizing abuse patterns
- Communication overhead: 176-448 bytes per token

## Blind RSA Variant

Simpler alternative for single-show scenarios:
- 2.75ms for batch of 1000 tokens
- Maps directly to NUT-22's BAT model (single-use blind tokens)
- Less flexible but lower implementation complexity

## IETF Standardization

- RFC 9474: Privacy Pass architecture
- RFC 9497: Token issuance protocol
- RFC 9578: Token type registry
- ARC/ACT drafts under Privacy Pass WG review

## Relevance to Ecash Mints

NUT-22 (Blind Authentication Tokens) is essentially a simplified version of this architecture:
- NUT-21 = Attester+Issuer (identity verification + token issuance)
- BATs = single-show anonymous credentials (like Blind RSA variant)
- Mint = Origin (validates tokens without identity)

The ARC/ACT models offer potential upgrades:
- Multi-show credentials could reduce re-authentication frequency
- Credit-based rate limiting could allow burst minting while penalizing sustained abuse
- But adds implementation complexity beyond what most mints need

For ehash-mint: NUT-22's single-show model is likely sufficient given the closed-loop mining pool context. ARC-style multi-show tokens would only matter at much higher scale.
