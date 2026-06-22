---
title: "Lightning Liquidity Marketplace Analysis — LSP Alternatives"
source: https://www.spark.money/research/lightning-liquidity-marketplace-analysis
type: article
tags: [liquidity, marketplace, magma, lightning-pool, liquidity-ads, alternatives]
date: 2026-06-22
confidence: high
summary: "Comparative analysis of liquidity provisioning: dedicated LSPs vs Magma P2P marketplace (2.6% APR large, 4%+ small), Lightning Pool (LND-only batch auctions), Liquidity Ads (BOLT #878, zero platform fees, CLN/Eclair only). Network Gini ~0.97."
---

# Lightning Liquidity Marketplace Analysis

Comprehensive comparison from Spark.money of three approaches to acquiring Lightning channel liquidity outside of dedicated LSPs.

## Three Models Compared

### 1. Magma P2P Marketplace (Amboss)

- **Model**: Peer-to-peer channel leasing via Amboss platform
- **Pricing**: APR-based — 2.6% for large channels (>1 BTC), 4%+ for smaller
- **Channel tiers**: 0.5M, 1M, 2.5M, 5M sats
- **Advantages**: Diverse counterparties, transparent pricing, any implementation
- **Disadvantages**: Manual management, no JIT onboarding, requires finding willing peers
- **Status**: Operational (amboss.space/magma)

### 2. Lightning Pool (Lightning Labs)

- **Model**: Batched uniform clearing-price auctions
- **Pricing**: Market-determined (auction-based)
- **Advantages**: Automated, institutional-grade
- **Disadvantages**: LND-only, limited adoption, centralized platform
- **Status**: Operational but niche

### 3. Liquidity Ads (BOLT #878)

- **Model**: Decentralized — nodes advertise willingness to fund via gossip
- **Pricing**: Dual fee structure (base + proportional), zero platform fees
- **Enforcement**: CSV timelock (trustless, no intermediary)
- **Discovery**: via `option_will_fund` in gossip
- **Advantages**: Censorship-resistant, no platform, trustless
- **Disadvantages**: No JIT onboarding flow, no mobile support, CLN/Eclair only (not LDK yet)
- **Status**: Production in CLN and Eclair; not implemented in LDK

## Network Concentration Data

- **Gini coefficient**: ~0.97 for capacity distribution (extreme concentration)
- Top nodes control vast majority of liquidity
- This affects all approaches equally — even decentralized ads concentrate around well-connected nodes

## Self-Provisioning via Splicing

Splicing (available in LDK v0.2) offers an alternative to repeated marketplace purchases:
- "One on-chain transaction + no downtime" for capacity adjustment
- Routing node operators can "monitor channel utilization and splice in additional funds"
- No intermediary needed once initial channels exist
- Limitation: every splice still requires an on-chain transaction

## Cost Comparison for 5M sat Inbound

| Method | Approximate Cost | Time to Open | Trust Model |
|--------|-----------------|--------------|-------------|
| LSP (LSPS1, Zeus) | Quote-based (~10-50K sats est.) | Instant (0-conf) | Trust LSP |
| Magma | ~130K sats/year (2.6% APR) | Confirmations needed | Trust peer |
| Liquidity Ads | Variable (market) | Confirmations needed | Trustless (CSV) |
| Self-open + splice | Mining fee only | Confirmations needed | Self-sovereign |

## Emerging: Statechains

- Spark/Breez pursuing statechains to bypass pre-funded channels entirely
- New L2 approach that eliminates Lightning liquidity constraints
- Not yet relevant for LSPS-consuming nodes but indicates market direction

## Implications for Receive-Heavy Nodes

For a node that primarily receives (like a mining payout mint):
1. Channels fill with inbound→local balance over time
2. Must periodically restore inbound via: new channel purchase, splice-in, or submarine swap
3. A diversified approach (2-3 channels from different sources) provides redundancy
4. Magma + LSP hybrid: one LSP channel (fast, 0-conf) + one Magma channel (cheaper, diverse counterparty)
