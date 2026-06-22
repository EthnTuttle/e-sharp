---
title: "LSP Economics and Fee Models"
type: concept
tags: [lsp, economics, fees, sustainability, business-model]
created: 2026-06-21
updated: 2026-06-21
confidence: medium
sources:
  - raw/articles/2026-06-21-lsp-economics-fee-models.md
  - raw/articles/2026-06-21-phoenix-splicing-lsp-architecture.md
---

# LSP Economics and Fee Models

## Fee Comparison (2026)

| Provider | Channel Open | Sending | Receiving | Model |
|----------|-------------|---------|-----------|-------|
| Phoenix (ACINQ) | Mining fee + 1,000 sat | 0.4% flat | Free | Splicing (single channel) |
| Zeus (Olympus) | 10K sat (<1M) / 1% (1M-5M) | 0 on purchased channels | Via JIT fee | 0-conf JIT |
| LSPS2 generic | max(min_fee, ppm × amount) | Per LSP policy | Deducted from first receive | JIT from payment |

## Two Dominant Pricing Models

1. **Fixed + proportional tiers** (Zeus): 10,000 sat flat or 1% based on amount. Simple, predictable.
2. **Pure proportional with floor** (LSPS2/Phoenix): Scales with payment size, minimum ensures profitability. More "financial services"-like.

## Capital Economics

**The core challenge**: LSPs must lock BTC in channels that may sit idle for weeks.

- Meaningful operation requires millions of dollars in locked BTC
- Channel utilization rates are typically low
- Rebalancing adds overhead (circular routing, submarine swaps)
- On-chain fee volatility creates unpredictable costs

**Revenue reality**: Lopp's data (expert-level operation) showed 17K sats earned in fees vs 31K sats spent on on-chain fees over 6 months. Routing alone is not viable.

## Sustainability Evidence

### Shutdowns

- **Voltage Flow 2.0** (Sept 2024): "Liquidity lock-up issues, added application complexity"
- **Mutiny Wallet** (Dec 2024): LDK LSP economics proved untenable

### Survivors' Revenue Models

| Provider | Why they survive |
|----------|-----------------|
| ACINQ | phoenixd enterprise revenue + 0.4% routing |
| Breez | SDK licensing (75+ integrations) |
| Zeus | Direct LSP fees + wallet features |
| Lightspark | Enterprise SaaS |

**Key insight**: Pure "LSP as business" models have failed. Survivors have alternative revenue streams or protocol-level cost reductions (splicing).

## Splicing's Economic Impact

Phoenix's transition from per-channel to per-operation pricing:
- Eliminated future risk pricing (the 1% was a risk premium)
- "Adding or removing funds doesn't add future risk and can be priced at current cost"
- 6x+ reduction in user costs while simplifying LSP operations

## Relevance to e#

For a mining pool mint receiving Lightning payments:
- **Payment size**: Pool payouts typically 50K-500K sats
- **JIT economics**: 10K sat fee on 500K sat payment = 2% (acceptable)
- **Pre-purchase (LSPS1)**: More predictable for known payout schedules
- **Running own LSP**: Unlikely economical unless serving many miners (capital requirements too high)

## See Also

- [[lsps-protocol-stack]] — Protocol fee parameters
- [[lsp-landscape-and-market]] — Market evolution and consolidation
- [[mint-liquidity-threshold-tuning]] — Related: mint liquidity management
