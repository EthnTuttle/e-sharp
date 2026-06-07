---
title: "Share Tokenization Landscape"
category: concept
sources:
  - raw/articles/2026-06-05-ecash-tides-cashu-sv2-proposal.md
  - raw/articles/2026-06-05-luxor-hashrate-derivatives.md
  - raw/articles/2026-06-05-dmnd-slice-payout-scheme.md
  - raw/articles/2026-06-05-ocean-tides-payout-system.md
  - raw/repos/2026-05-28-threshold-hashpool-settlement-design.md
created: 2026-06-05
updated: 2026-06-05
tags: [share-tokenization, ecash, hashrate, derivatives, hashpool, ehash, TIDES, cashu, bearer-tokens, landscape]
aliases: [hashrate tokenization, share tokens, mining tokens]
confidence: high
volatility: warm
verified: 2026-06-05
summary: "Three-layer landscape of hashrate commoditization: (1) pool-internal accounting (TIDES, PPLNS — non-transferable), (2) ecash share tokens (hashpool, ehash — bearer instruments per share), (3) institutional derivatives (Luxor forwards — aggregated). Maps how traditional payout scoring translates into tokenized representations and identifies ehash's unique position."
---

# Share Tokenization Landscape

> Mining shares can be represented at three levels of abstraction: internal ledger entries (all pools), bearer ecash tokens (hashpool/ehash), and institutional derivatives contracts (Luxor). This article maps the landscape and identifies how each approach handles the fundamental scoring-to-token translation.

## Three Layers of Hashrate Commoditization

### Layer 1: Pool-Internal Accounting (Non-Transferable)

All pools maintain internal share records. These are ledger entries, not instruments.

| System | Scoring | Transfer | Settlement | Risk |
|--------|---------|----------|-----------|------|
| OCEAN TIDES | N=8D window, difficulty-weighted | None | Coinbase direct | Miner variance |
| Braiins FPPS | 24-48hr fee average | None | LN/on-chain | Pool treasury |
| DMND SLICE | MMEV-normalized slices | None | TBD | Miner variance |
| Traditional PPLNS | Fixed-N window | None | Pool withdrawal | Miner variance |

Properties: no bearer property, no privacy, no secondary market, pool-trust-dependent.

### Layer 2: Ecash Share Tokens (Bearer Instruments)

Mining shares represented as cryptographic bearer tokens. The ehash/hashpool layer.

| System | Token Type | Denomination | Settlement | Status |
|--------|-----------|-------------|-----------|--------|
| **ehash** | Cashu BDHKE | Difficulty tranches | Lightning melt (LDK) | Active development |
| **hashpool** | Cashu BDHKE | Epoch-specific | Coinbase + ecash fallback | Active development |
| **Ecash-TIDES proposal** | Cashu BDHKE | Difficulty targets | Swap-based (multi-payout) | Design phase |

Properties: bearer (transferable), privacy (blind signatures), secondary market possible, mint-trust-required.

### Layer 3: Institutional Derivatives (Aggregated Contracts)

Future hashrate output traded as financial instruments between institutions.

| System | Instrument | Granularity | Settlement | Scale |
|--------|-----------|------------|-----------|-------|
| **Luxor** | NDFs (cash) + DFs (physical) | PH/s-days | OTC, counterparty | $500M+, 120+ participants |
| **Hashprice Index** | Reference rate | USD/PH/s/day | Index-based | Benchmark |

Properties: institutional-only, counterparty risk, no individual share granularity, regulated.

## ehash's Unique Position

ehash occupies a novel middle ground:

```
Individual shares    ←→    Bearer transferability    ←→    Accessible to anyone
(Layer 1 granularity)       (Layer 2 property)            (Layer 2+3 accessibility)
```

- More granular than Luxor derivatives (individual shares, not PH/s-days)
- More liquid than pool accounting (bearer tokens, tradeable via Cashu)
- More accessible than institutional markets (no KYC, no OTC desk)
- More private than internal accounting (blind signatures, unlinkable)

## Scoring → Token Translation

How traditional payout math maps onto token properties:

### TIDES Share → ehash Token

| TIDES Property | Token Representation |
|---------------|---------------------|
| Share difficulty weight | Token denomination (difficulty tranche keyset) |
| Window eligibility (8 blocks avg) | Token validity period / keyset lifecycle |
| Proportional reward per block | Melt value = (block_reward × token_difficulty) / total_window_difficulty |
| Fee rate flag | Keyset metadata or mint-level fee parameter |
| Timestamp at work issuance | Token issuance timestamp (anti-replay) |

### Key Translation Challenges

1. **Multi-payout vs single-spend**: TIDES shares get ~8 payouts; tokens are single-spend
   - hashpool solution: epoch-based (one payout per epoch, keyset rotates at block)
   - ehash solution: keyset lifecycle state machine (Active → Calculating → Melting → Expired)
   - Ecash-TIDES proposal: swap-based (redeem → receive reward + replacement token)

2. **Difficulty adjustment mid-window**: if network difficulty changes, share weights shift
   - TIDES: recalculates window boundaries at each block using current difficulty
   - ehash: difficulty-tranche denominations are fixed at issuance; adjustment handled by keyset rotation

3. **Fee inclusion**: who gets transaction fees?
   - TIDES/PPLNS: full block reward (subsidy + fees) distributed proportionally
   - ehash: melt value includes actual block reward (subsidy + fees) at calculation time
   - FPPS: smoothed average (doesn't directly apply to tokenized model)

## hashpool vs ehash: Settlement Comparison

| Dimension | hashpool | ehash |
|-----------|----------|-------|
| Epoch trigger | Block found | Configurable (LN liquidity threshold) |
| Primary settlement | Coinbase direct (on-chain) | Lightning melt (LDK) |
| Fallback | Ecash (BTC-backed tokens) | On-chain (future) |
| Token lifecycle | Epoch-scoped (new keyset per block) | Multi-block (keyset spans lifecycle) |
| Double-spend prevention | Accumulating melt quotes (burn at contribution) | Standard Cashu spend-check |
| Auditability | Keyset ID in coinbase scriptSig | Mint database (trust-based) |
| Solo mode | Not supported | Yes (auto-fallback) |

## Market Dynamics of Share Tokens

If share tokens become tradeable, several dynamics emerge:

### Price Discovery
- Token price = discounted expected remaining window value
- Discount factors: time remaining in window, current fee environment, pool luck history
- New share tokens worth more (more remaining payouts); aging tokens approach zero

### Liquidity Premium
- Tokens traded before maturation carry a liquidity discount (seller wants cash now)
- Buyer captures remaining window value at a discount
- This is functionally equivalent to Luxor DFs at individual-share granularity

### Information Asymmetry
- Pool operators know current share log state (can estimate token value precisely)
- Token buyers may not (especially if share log is private)
- OCEAN's transparent log mitigates this; private pools create adverse selection risk

## Forward Curve Integration Opportunity

Luxor forward prices embed implied network parameters (hashrate growth, difficulty, fees). These same parameters determine ehash token melt value. Potential integration:

- ehash melt pricing could reference Luxor BTC hashprice for fair-value estimation
- Token secondary market prices should converge toward Luxor-implied per-share value
- Arbitrage between institutional forwards and ecash tokens creates price efficiency

## See Also

- [[mining-pool-payout-scheme-mathematics|Mining Pool Payout Scheme Mathematics]] ([Mining Pool Payout Scheme Mathematics](mining-pool-payout-scheme-mathematics.md)) — the underlying scoring math
- [[mining-pool-payout-attacks-and-risks|Mining Pool Payout Attacks & Risks]] ([Mining Pool Payout Attacks & Risks](mining-pool-payout-attacks-and-risks.md)) — attack surface for each layer
- [[mining-pool-ln-payout-flows|Mining-Pool Lightning Payout Flows]] ([Mining-Pool Lightning Payout Flows](mining-pool-ln-payout-flows.md)) — the LN delivery rail
- [[bitcoin-lightning-mint-operations|Bitcoin / Lightning / Mint Operations]] ([Bitcoin / Lightning / Mint Operations](bitcoin-lightning-mint-operations.md)) — running the mint

## Sources

- [Ecash TIDES Proposal (Delving Bitcoin)](../../raw/articles/2026-06-05-ecash-tides-cashu-sv2-proposal.md)
- [Luxor Hashrate Derivatives](../../raw/articles/2026-06-05-luxor-hashrate-derivatives.md)
- [DMND SLICE Payout Scheme](../../raw/articles/2026-06-05-dmnd-slice-payout-scheme.md)
- [OCEAN TIDES Documentation](../../raw/articles/2026-06-05-ocean-tides-payout-system.md)
- [Hashpool Settlement Design](../../raw/repos/2026-05-28-threshold-hashpool-settlement-design.md)
