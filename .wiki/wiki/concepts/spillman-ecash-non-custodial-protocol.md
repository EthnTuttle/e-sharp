---
title: "Spillman-Channel Ecash: Non-Custodial Mint Funding Protocol"
type: concept
tags: [ecash, spillman-channel, non-custodial, MuSig2, taproot, payment-channel, cashu, self-custody]
created: 2026-06-06
updated: 2026-06-06
confidence: high
sources:
  - 2026-06-06-spillman-ecash-non-custodial-credit
  - 2026-06-06-moonsettler-credit-based-ecash
  - 2026-06-06-ark-labs-virtual-channels-spillman
  - 2026-06-06-nut-xx-offline-spilman-channels
  - 2026-06-06-musig2-security-concurrent-sessions
---

# Spillman-Channel Ecash: Non-Custodial Mint Funding Protocol

A protocol (proposed by Luke Childs, Nov 2024) that replaces custodial ecash mint deposits with self-custodial credit contracts using modernized Spillman payment channels. User funds sit in a 2-of-2 MuSig2 multisig with the mint, redeemable for ecash tokens only at payment time, reducing custody exposure from "entire balance indefinitely" to "single transaction value for seconds."

## The Problem

Standard ecash mints (Cashu, etc.) require users to deposit full balances into mint custody. With 1,000 users depositing $1,200/month each, the mint custodies $1.2M — creating both theft incentive and attack target. The mint is trusted not to steal.

## Core Insight

Spillman channels (unidirectional, time-bounded) were historically abandoned because those properties are deficiencies for general payment use. But for ecash mint funding, they are features:
- **Unidirectional**: Users primarily spend, not receive — one-way channels work
- **Time-bounded**: Users already make monthly deposits — monthly expiry aligns naturally

## Protocol Construction

### Setup (Monthly)
1. User and mint create a 2-of-2 MuSig2 aggregate key (appears as single P2TR output on-chain)
2. User creates funding TX to this key but does NOT broadcast
3. Mint cosigns a refund TX spending full balance back to user with `nLockTime` = 1 month ahead
4. User broadcasts funding TX — contract is now active

### Payment Flow
1. User creates TX spending funding output: `mint_amount` to mint + `change` to self
2. User sends partial MuSig2 signature to mint
3. Mint aggregates into valid TX but does NOT share back (this is mint's unilateral exit)
4. Mint issues equivalent ecash tokens to user
5. User immediately spends tokens — custody lasted seconds

### State Updates
Each payment creates a new TX spending the same funding output with incrementally more going to the mint. The mint only needs the latest state (monotonically increasing value = no complex state management).

### Monthly Rollover
User and mint cooperatively spend the funding output:
- Pay mint the cumulative redeemed credits
- Pay remaining balance into new contract for next month
- User can attach new input to top up

Result: 1 on-chain TX/month covers settlement + renewal.

### Exit Paths
| Path | Mechanism | When |
|------|-----------|------|
| Cooperative close | Both sign new TX splitting funds | Anytime |
| Mint unilateral exit | Broadcast latest state update | Anytime |
| User unilateral exit | Broadcast refund TX | After nLockTime expiry |

All paths are MuSig2 taproot key-path spends — no script revealed on-chain.

## On-Chain Economics

| Fee Environment | Rollover Cost | % of $1,200/month |
|-----------------|---------------|-------------------|
| Low (1-2 sat/vB) | ~$0.15 | 0.01% |
| Moderate (10-20 sat/vB) | ~$1.50 | 0.13% |
| High (50-100 sat/vB) | ~$7.50 | 0.63% |
| Extreme (200+ sat/vB) | ~$20+ | 1.7% |

Even at extreme fees, monthly overhead is comparable to credit card processing fees.

## Privacy Model

- **Intra-mint payments**: Full ecash privacy preserved (blind signatures, unlinkability)
- **Lightning payments out**: Mint sees timing/amount correlation between credit→token swap and token→LN swap
- **Mitigation**: Hold ~5% balance as custodial ecash tokens to fuzz amounts/timing (user-configurable privacy/custody tradeoff)

## Security Considerations

### MuSig2 Nonce Management (Critical)

The mint runs concurrent signing sessions with many users simultaneously. BIP-327 mandates:
- Never reuse secnonce (extraction of secret key)
- Never derive nonces deterministically (adversary can force reuse)
- Maintain perfect session isolation
- Handle crash recovery without replaying nonces

The concurrent session attack (Drijvers et al.) is directly relevant: an attacker opening many sessions could forge signatures on unintended messages. See [[musig2-security-concurrent-sessions]].

### Known Limitations
- **Send only**: Cannot trustlessly receive (receive custodially, spend first)
- **Monthly on-chain TX**: Required for renewal (compare: Lightning channels persist indefinitely)
- **Mint must exit before expiry**: If mint doesn't broadcast latest state before nLockTime, user reclaims everything
- **Liquidity pressure**: Mint's funds are locked in credit contracts; bulk LN withdrawals may exceed liquid float

### Unaddressed in Proposal
- Concurrent payment handling (sequential updates only described)
- Nonce lifecycle management for high-throughput mints
- Crash recovery mid-signing-session

## Implementation Status

- **Conceptual spec**: Luke Childs' gist (complete protocol description)
- **NUT-XX specification**: cashubtc/nuts PR #296 (formal Cashu NUT for Spilman channels, Oct 2025)
- **Working demo**: SatsAndSports/cdk PR#1 — 1,000 micropayments tested, Rust implementation
- **CDK dependency**: Upstream PR #1195 (SIG_ALL support) required for production

## Intellectual Lineage

```
Chaum (1982) → Spillman channels (2013) → abandoned for Lightning (2016)
                                                    ↓
moonsettler credit ecash (2024) ←── Ark virtual channels (2024)
                    ↓                        ↓
         Luke Childs: Spillman + Ecash (Nov 2024)
                    ↓
         NUT-XX specification (Oct 2025)
         SatsAndSports demo implementation
```

## Relevance to ehash

The ehash-mint currently uses custodial ecash for share tokenization. Spillman channels could:
- Allow miners to hold share-tokens in self-custody between payouts
- Reduce mint custody risk as the token pool grows
- Align monthly contracts with difficulty adjustment epochs or payout windows

However, the ehash use case is primarily **receive** (miners earn tokens), not spend — the opposite of what Spillman channels optimize for. The reverse-channel construction (mint→merchant) described in the proposal may be more applicable.

## See Also

- [[non-custodial-ecash-landscape]] — full comparison of approaches (TEE, Fedimint, statechains, Spillman)
- [[nimdolf-mint-delegation]] — companion protocol for mint liveness failure
- [[ecash-mint-dos-threat-model]] — mint security context
- [[cashu-nut-compliance-checklist]] — NUT protocol ecosystem
- [[share-tokenization-landscape]] — ecash tokens in mining context
