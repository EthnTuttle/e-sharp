---
title: "Analysis of Bitcoin Pooled Mining Reward Systems"
source: "https://arxiv.org/abs/1112.4980"
type: papers
ingested: 2026-06-05
tags: [mining-pool, payout-schemes, PPLNS, PPS, pool-hopping, variance, game-theory, foundational]
summary: "Landmark 2011 paper defining the mathematical framework for ALL pool payout schemes. Derives PPS reserve formulas, PPLNS variance, score-based decay functions, and proves hopping immunity conditions. Every subsequent paper and production pool builds on this vocabulary."
credibility: high
---

# Analysis of Bitcoin Pooled Mining Reward Systems (Rosenfeld, 2011)

> The canonical academic reference for mining pool reward scheme mathematics. Defines the formal framework that TIDES, SLICE, hashpool, and ehash all build upon.

## Core Model

- Each hash has probability `1/(2^32 * D)` of being a valid block (D = network difficulty)
- Each share has probability `p = 1/D` of being a block
- Expected payout per share under fee f: `(1-f) * p * B` where B = block reward
- Round length (time between blocks for a pool) is geometrically distributed

## Proportional Payout

- Formula: each share in the round gets `(1-f) * B / n` where n = total shares in round
- **Hopping vulnerability**: break-even at ~43.5% of expected round length. Shares submitted early are disproportionately valuable because rounds can be short (geometric distribution). A hopper joining at start and leaving at 43.5% mark earns above fair value.
- Expected hopper advantage: up to ~35% over honest miners in proportional pools

## Pay-Per-Share (PPS)

- Formula: immediate payment of `(1-f) * p * B` per share regardless of block discovery
- **Zero miner variance** — deterministic income per share
- **Full operator variance** — operator bears all risk; effectively solo-mining at pool capacity
- **Reserve requirement**: to keep bankruptcy probability below δ, operator must maintain: `R = B * ln(1/δ) / (2f)`
- Example: f=5%, δ=0.1% → R ≈ 69B (69 block rewards in reserve)
- Operator's expected revenue: f * p * B per share (the fee)

## Pay-Per-Last-N-Shares (PPLNS)

- Choose fixed N. When block found, pay `(1-f) * B / N` to each of the last N shares
- **Variance**: approximately `p * B² / N` (N times better than solo mining)
- **Variance-maturity tradeoff invariant**: `variance * maturity_time = (1/2) * (pB)²`
  - Larger N = lower variance but longer time to reach expected earnings
  - This product is invariant regardless of the specific PPLNS implementation
- **Hopping resistance**: increases with N. Sufficiently large N makes hopping unprofitable because shares persist across round boundaries
- Unit-PPLNS variant stores per-share "units" = p at submission time for difficulty-adjustment robustness

## Score-Based / Geometric Method

- Scoring function: `s = exp(T/C)` with exponential time decay
- Decay rate: `r = 1 - p + p/c` where c is operator's chosen variable fee parameter
- Worker k's accumulated score: `S_k += s * p * B` per share
- Payment at block: `(1-f) * (r-1) * S_k / (s*p)`
- Expected payout per share: `(1-f) * (1-c) * p * B`
- **Unconditionally hopping-proof**: exponential decay means only methods rewarding solely the "winning" share moment can be hopping-immune. Geometric method achieves this.
- Variable fee c absorbs operator risk; c=0 → PPS (all risk to operator), c=1 → proportional (all risk to miner)

## MPPS / SMPPS Buffer Mechanics

- Pool maintains buffer: `R = total_blocks_earned - total_PPS_owed`
- When R > 0: pay full PPS immediately
- When R < 0: distribute proportionally: miner with due w gets `w*B / (-R)`
- Buffer follows 1D Brownian motion — guaranteed to hit any negative level with probability 1 (eventual bankruptcy without reserves)

## Double Geometric Method (DGM)

- Hybrid: operator retains earnings during lucky rounds (building buffer) for redistribution during unlucky rounds
- Parameters: o (operator's share of hopping-proof component), c (cross-round smoothing)
- Allows continuous tradeoff between PPS-like stability and PPLNS-like risk sharing

## Lie-in-Wait Attack

- Attacker delays block submission to accumulate shares in other pools
- Maximum gain with m pools: `m * h * B / (4 * H₀)` where h = attacker hashrate, H₀ = network hashrate
- Only viable for large miners across multiple pools; negligible for typical participants

## Key Invariants for Tokenization Design

1. Any hopping-proof scheme must decouple payout from round boundaries (no "fresh round" advantage)
2. PPS-family schemes require operator reserves proportional to 1/fee — lower fees = higher bankruptcy risk
3. PPLNS variance reduction is exactly N-fold vs solo mining — window size directly controls risk
4. The variance-maturity product is conserved: you cannot reduce variance without increasing maturity time

## Sources

- Full paper: https://arxiv.org/abs/1112.4980
- HTML rendering: https://ar5iv.labs.arxiv.org/html/1112.4980
