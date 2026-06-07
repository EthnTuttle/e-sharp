---
title: "Mining Pool Payout Scheme Mathematics"
category: concept
sources:
  - raw/papers/2026-06-05-rosenfeld-pooled-mining-reward-systems.md
  - raw/papers/2026-06-05-rpplns-randomised-pplns.md
  - raw/articles/2026-06-05-payout-methods-comparison-dcentral.md
  - raw/articles/2026-06-05-ocean-tides-payout-system.md
created: 2026-06-05
updated: 2026-06-05
tags: [payout-schemes, PPS, FPPS, PPLNS, TIDES, SLICE, variance, mathematics, scoring]
aliases: [payout math, reward schemes, share scoring]
confidence: high
volatility: cold
verified: 2026-06-05
summary: "Formal mathematics of all production mining pool payout schemes. Covers PPS reserve formulas, PPLNS variance-maturity invariant, FPPS fee smoothing, score-based decay, TIDES window calibration (N=8D), and SLICE MEV-normalization. The foundational vocabulary for ehash's share-to-token conversion."
---

# Mining Pool Payout Scheme Mathematics

> Every pool payout scheme is a specific answer to: "how do we divide block rewards among miners who contributed shares?" The schemes differ in who bears variance, how shares are scored, and what window of work is eligible. ehash tokenizes shares into ecash — understanding the scoring math is prerequisite to understanding what the tokens represent.

## Primitives

- **Network difficulty** D: determines probability that a hash is a valid block
- **Share probability** p = 1/D: probability any share is actually a block
- **Block reward** B: subsidy + transaction fees for the found block
- **Fair share value**: (1-f) × p × B per share (where f = pool fee)
- **Round**: period between consecutive blocks found by the pool (geometrically distributed)

## PPS (Pay-Per-Share)

**Formula**: `payment = (1-f) × p × B` per share, immediately.

Properties:
- Zero miner variance (deterministic income)
- Operator bears ALL variance (effectively solo-mining at pool capacity)
- **Reserve requirement** to keep bankruptcy probability below δ: `R = B × ln(1/δ) / (2f)`
  - At f=5%, δ=0.1%: requires 69 block rewards in reserve
  - Lower fees → exponentially higher reserve requirements
- Operator's expected revenue: f × p × B per share (just the fee)

## FPPS (Full Pay-Per-Share)

**Formula**: `payment = (Block Subsidy + Avg TX Fees) / D × Share Difficulty`

- Uses **24-48 hour moving average** of recent block transaction fees
- Smooths fee volatility for miners; pool absorbs fee variance
- **Lag problem**: during fee spikes, FPPS underpays vs actual (PPLNS/TIDES capture real fees)
  - April 2024 halving: 75% fee share → FPPS pools massively underpaid for 24-48hrs
- Pool risk: subsidy variance (same as PPS) PLUS fee estimation error
- Typical fees: 3-4% (highest among all schemes)

## PPS+ (hybrid)

- Subsidy: paid as PPS (deterministic)
- Transaction fees: distributed proportionally per block found (like PPLNS)
- Miner gets: stable subsidy income + actual fee upside
- Pool bears: subsidy variance only (reduced risk vs FPPS)

## PPLNS (Pay-Per-Last-N-Shares)

**Formula**: when block found, pay `(1-f) × B / N` to each of the last N shares.

Properties:
- **Variance**: approximately `p × B² / N` (N times better than solo)
- **Variance-maturity invariant**: `variance × maturity_time = (1/2) × (pB)²`
  - Larger N = lower variance but longer time to reach expected earnings
  - This product is conserved regardless of implementation details
- **Hopping resistance**: proportional to N
  - Small N: vulnerable (round boundaries exploitable)
  - Large N (TIDES-style): hopping-proof (shares persist across many blocks)
- Typical fees: 0-2% (pool bears no variance)

## TIDES (OCEAN's calibration)

**Window**: N = 8D (eight times network difficulty in shares)

- Each share rewarded ~8 times on average before exiting window
- 99.97% probability of at least one payout per share
- Variable-difficulty accounting: `share_weight = share_difficulty`
- Non-custodial: payouts via coinbase transaction directly
- Anti-hopping: timestamps from work issuance (not submission); ramp-up period

## SLICE (DMND's MEV-aware variant)

- Same 8-block rolling window as TIDES but subdivided into dynamic time-based "slices"
- Slices terminate on: new block found OR maximum mempool fees increase by threshold X
- Addresses temporal unfairness: shares valued against MMEV (Maximum Mempool Extractable Value) at slice creation
- Separates subsidy (by hashrate) from fees (by hashrate × template value via Job Declaration)
- Fixed pool-difficulty weighting (not variable-difficulty like TIDES)

## Score-Based / Geometric Method

**Scoring function**: `s = exp(T/C)` with exponential time decay

- Decay rate: `r = 1 - p + p/c` (c = operator-chosen risk parameter)
- Worker score: `S_k += s × p × B` per share
- Payment at block: `(1-f) × (r-1) × S_k / (s×p)`
- **Unconditionally hopping-proof** (exponential decay eliminates round-boundary exploitation)
- Parameter c tunes operator risk: c=0 → PPS, c=1 → proportional

## RPPLNS (Randomized PPLNS)

- Replaces deterministic queue with randomized "bag" of N shares
- New share displaces random existing share (probability s_j/N)
- **Provably hop-proof** for any N (Theorem 3): reward independent of time allocation across pools
- State space O(N^m) vs m^N for deterministic PPLNS → enables formal verification
- Honest mining proven dominant strategy for pool ownership ≤ 35%

## Fee/Risk Spectrum

```
← Miner bears variance                    Pool bears variance →
   PPLNS (0-2%)  ←→  PPS+ (2-2.5%)  ←→  PPS (2-4%)  ←→  FPPS (3-4%)
   
   Low pool risk                           High pool risk
   Full block upside for miner             Smoothed/deterministic for miner
```

## Key Invariants for ehash Design

1. **Hopping-proof ⟹ no round advantage**: any scheme where "fresh" shares are worth more than "old" shares is hoppable
2. **PPS reserve ∝ 1/fee**: cannot offer low-fee PPS without massive reserves (or bankruptcy risk)
3. **Variance reduction = N-fold**: window size directly controls miner risk
4. **Variance-maturity conserved**: you cannot reduce variance without increasing convergence time
5. **FPPS lags reality**: moving averages always underpay during spikes and overpay during troughs
6. **Token transferability may break proofs**: RPPLNS hop-proof property assumes shares require mining; tradeable tokens violate this assumption

## See Also

- [[mining-pool-payout-attacks-and-risks|Mining Pool Payout Attacks & Risks]] ([Mining Pool Payout Attacks & Risks](mining-pool-payout-attacks-and-risks.md)) — the attack surface these schemes must withstand
- [[share-tokenization-landscape|Share Tokenization Landscape]] ([Share Tokenization Landscape](share-tokenization-landscape.md)) — how these scoring models map onto bearer tokens
- [[mining-pool-ln-payout-flows|Mining-Pool Lightning Payout Flows]] ([Mining-Pool Lightning Payout Flows](mining-pool-ln-payout-flows.md)) — the delivery rail (separate from scoring)
- [[mint-liquidity-threshold-tuning|Mint Liquidity Threshold Tuning]] ([Mint Liquidity Threshold Tuning](mint-liquidity-threshold-tuning.md)) — ehash's keyset rotation trigger

## Sources

- [Rosenfeld 2011 — Pooled Mining Reward Systems](../../raw/papers/2026-06-05-rosenfeld-pooled-mining-reward-systems.md)
- [RPPLNS — Randomised PPLNS](../../raw/papers/2026-06-05-rpplns-randomised-pplns.md)
- [OCEAN TIDES Documentation](../../raw/articles/2026-06-05-ocean-tides-payout-system.md)
- [Payout Methods Comparison](../../raw/articles/2026-06-05-payout-methods-comparison-dcentral.md)
- [DMND SLICE](../../raw/articles/2026-06-05-dmnd-slice-payout-scheme.md)
