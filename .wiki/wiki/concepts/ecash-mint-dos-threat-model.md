---
title: "Ecash Mint DoS Threat Model"
category: concept
sources:
  - raw/articles/2026-06-05-ecash-privacy-rate-limiting-impossibility.md
  - raw/articles/2026-06-05-nut21-nut22-clear-blind-authentication.md
  - raw/articles/2026-06-05-cashu-vulnerability-disclosure-conduition.md
  - raw/articles/2026-06-05-cdk-dos-protection-changelog.md
created: 2026-06-05
updated: 2026-06-05
tags: [security, DoS, threat-model, ecash, cashu, mint-operations, rate-limiting]
aliases: [mint threat model, ecash DoS vectors, cashu attack surface]
confidence: high
volatility: warm
verified: 2026-06-05
summary: "Comprehensive threat model for Cashu ecash mints identifying 8 attack vectors across 4 layers (network, protocol, economic, operational). Includes the fundamental privacy-rate-limiting impossibility and ehash-mint-specific mitigations leveraging the closed-loop mining pool context."
---

# Ecash Mint DoS Threat Model

> The fundamental challenge: blind signature ecash cannot simultaneously achieve sender anonymity, abuse prevention, and scalability. Any two can be achieved; all three cannot. This threat model maps attack vectors and mitigations for a production Cashu mint, acknowledging this structural constraint.

## The Impossibility Trilemma

Rate limiting requires identity. Privacy requires anonymity. The spent-token database grows linearly. Traditional proxy-layer rate limiting is:
- Effective against naive single-IP flooding
- Trivially bypassed via Tor/VPNs/botnets
- Creates false positives for legitimate users behind NATs
- Fundamentally disconnected from economic identity

## Attack Vectors

### Layer 1: Network

| Vector | Description | Impact | Mitigation |
|--------|-------------|--------|------------|
| **Request flooding** | High-frequency requests to any endpoint | CPU/memory exhaustion | Reverse proxy rate limiting (Caddy/nginx) + tower-governor |
| **TLS handshake flood** | Many incomplete TLS connections | TLS terminator resource exhaustion | Proxy-level connection limits, SYN cookies |
| **Sv2 connection flood** | Many Noise protocol handshakes on :34266 | Listener resource exhaustion | Firewall allowlisting, connection limits per peer |

### Layer 2: Protocol

| Vector | Description | Impact | Mitigation |
|--------|-------------|--------|------------|
| **Batch amplification** | Oversized arrays in swap/mint/melt requests | Single request → disproportionate server work | CDK max_inputs/max_outputs (1000), request body size limits |
| **Restore endpoint abuse** | Tight-loop calls to /v1/restore (36+ req/burst) | DB scanning load, connection pool exhaustion | Transaction-tier rate limiting (20/min), NUT-22 BAT gating |
| **Keyset ID collision** | NUT-13 poisonous airdrop via 31-bit collisions | Token theft via blinding factor reuse | Closed-loop mint (don't accept external tokens), CDK v2 256-bit IDs |
| **Spent-token DB growth** | Many small swaps forcing linear storage growth | Database bloat until keyset rotation | Keyset rotation epochs, max swap frequency per BAT |

### Layer 3: Economic

| Vector | Description | Impact | Mitigation |
|--------|-------------|--------|------------|
| **Free-riding** | Consuming blind-signing resources without backing | Unbacked token issuance | ehash payment method (tokens only issued for verified hashrate) |
| **Lightning liquidity drain** | Many small melt requests depleting LN channels | Liquidity exhaustion, rebalancing costs | Melt amount minimums, rate-limited melt quotes, threshold tuning |

### Layer 4: Operational

| Vector | Description | Impact | Mitigation |
|--------|-------------|--------|------------|
| **Memory leakage** | CDK Secret type Clone allows uncontrolled duplication | Key material in swap/dump/core files | Upgrade to CDK with ZeroizeOnDrop; avoid Clone on secrets |
| **Balance manipulation** | Exploit race conditions in concurrent redemption | Double-spend / accounting mismatch | Atomic DB operations, watchdog circuit breaker |

## ehash-mint's Structural Advantage

The mining pool context is NOT a general-purpose public mint:

1. **Miners are authenticated via Sv2 Noise**: natural identity layer (analogous to NUT-21 OAuth)
2. **Token issuance is anchored to hashrate**: proof-of-work IS the rate limit for minting
3. **Bounded anonymity set**: pool members only, not arbitrary public
4. **Closed-loop redemption**: tokens redeemed only by the same population that earns them

This means the impossibility trilemma is less severe — identity is already established at the Sv2 layer, and the HTTP Cashu API is the only surface needing external rate limiting.

## Defense-in-Depth Layers

```
┌─────────────────────────────────────────────────┐
│ Layer 5: Monitoring & Kill Switch               │
│   Watchdog (shutdown on balance mismatch)       │
│   Alerting on anomalous request patterns        │
├─────────────────────────────────────────────────┤
│ Layer 4: Protocol-Level Auth (NUT-22)           │
│   Blind auth tokens gate expensive operations   │
│   Single-use tokens = natural per-request cost  │
├─────────────────────────────────────────────────┤
│ Layer 3: Application Rate Limiting              │
│   tower-governor: tiered per-endpoint limits    │
│   CDK: max_inputs/max_outputs/secret_length     │
├─────────────────────────────────────────────────┤
│ Layer 2: Reverse Proxy                          │
│   Caddy: TLS termination + connection limits    │
│   IP-based rate limiting (first line of defense)│
├─────────────────────────────────────────────────┤
│ Layer 1: Network / Firewall                     │
│   Sv2 :34266 allowlisted to known peers only    │
│   RPC/admin ports on localhost only             │
└─────────────────────────────────────────────────┘
```

## What Rate Limiting Leaks

Even IP-based rate limiting reveals information:
- Hitting limits creates a distinguishing event
- Differential treatment creates user classes
- The existence of enforcement signals monitoring

In ehash-mint's closed-loop context, this is acceptable — miners are already identified at the Sv2 layer. The privacy promise is about **token unlinkability** (which mint can't link which token to which miner at swap/melt time), not about hiding the fact that a miner exists.

## See Also

- [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md)) — Layer 2 boundary
- [[mint-liquidity-threshold-tuning|Mint Liquidity Threshold Tuning]] ([Mint Liquidity Threshold Tuning](../concepts/mint-liquidity-threshold-tuning.md)) — economic limits context
- [[ecash-mint-rate-limiting-implementation|Ecash Mint Rate Limiting Implementation]] ([Ecash Mint Rate Limiting Implementation](../concepts/ecash-mint-rate-limiting-implementation.md)) — concrete implementation guide
- [[cashu-blind-authentication|Cashu Blind Authentication (NUT-21/22)]] ([Cashu Blind Authentication](../concepts/cashu-blind-authentication.md)) — protocol-level auth

## Sources

- [Privacy-Rate-Limiting Impossibility](../../raw/articles/2026-06-05-ecash-privacy-rate-limiting-impossibility.md) — fundamental trilemma
- [NUT-21/22 Specs](../../raw/articles/2026-06-05-nut21-nut22-clear-blind-authentication.md) — protocol-level auth
- [Cashu Vulnerability Disclosure](../../raw/articles/2026-06-05-cashu-vulnerability-disclosure-conduition.md) — keyset collision attacks
- [CDK DoS Protection](../../raw/articles/2026-06-05-cdk-dos-protection-changelog.md) — implementation timeline
