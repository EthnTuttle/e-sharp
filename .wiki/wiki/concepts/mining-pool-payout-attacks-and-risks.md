---
title: "Mining Pool Payout Attacks & Risks"
category: concept
sources:
  - raw/papers/2026-06-05-eyal-miners-dilemma-block-withholding.md
  - raw/papers/2026-06-05-rosenfeld-pooled-mining-reward-systems.md
  - raw/papers/2026-06-05-rpplns-randomised-pplns.md
  - raw/articles/2026-06-05-ocean-tides-payout-system.md
created: 2026-06-05
updated: 2026-06-05
tags: [pool-attacks, pool-hopping, block-withholding, selfish-mining, BWH, PPS-bankruptcy, security, game-theory]
aliases: [pool attacks, payout risks, mining attacks]
confidence: high
volatility: cold
verified: 2026-06-05
summary: "Security analysis of mining pool payout schemes: pool hopping (proportional break-even at 43.5%), block withholding (Nash equilibrium proves non-attack is unstable), selfish mining (threshold 25-33%), PPS bankruptcy risk (reserves ∝ 1/fee), and new attack vectors from share tokenization (short-selling + BWH, arbitraging pool luck)."
---

# Mining Pool Payout Attacks & Risks

> Mining pool payout schemes are adversarial environments. Every scoring method has known attack vectors. When shares become transferable tokens, new attack surfaces emerge. This article catalogs the threat model ehash must consider.

## Pool Hopping

**Attack**: join a pool early in a round, leave when expected marginal reward drops below solo mining.

- **Vulnerable schemes**: proportional payout (break-even at ~43.5% of expected round length)
- Hopper advantage: up to ~35% over honest miners
- Exploits the geometric distribution of round lengths: early shares are disproportionately valuable because short rounds are more likely than long rounds

**Mitigations**:
- Large-N PPLNS (shares persist across rounds → no boundary to exploit)
- Score-based / geometric decay (exponential weighting → no "early round" advantage)
- TIDES (N=8D, shares rewarded ~8 times → hopping gains nothing)
- RPPLNS (proven hop-proof regardless of N)

**ehash relevance**: ehash's TIDES-based model with large window is inherently hop-resistant. Difficulty-tranche tokens spanning multiple blocks eliminate round boundaries.

## Block Withholding (BWH) / The Miner's Dilemma

**Attack**: infiltrate competing pool with miners who submit shares but never submit valid blocks.

- Infiltrators earn proportional reward for shares (free-riding)
- Victim pool's effective hashrate reduced → fewer blocks → less revenue
- **Nash equilibrium analysis** (Eyal 2015): NOT attacking is **not** a Nash equilibrium
  - Each pool always has unilateral incentive to deviate and attack
  - When both attack: tragedy-of-the-commons (both earn less)
  - Current cooperative state maintained by reputation, not mechanism design

**Detection**: extremely difficult — looks identical to normal variance (unlucky streaks). Detectable statistically only over long periods with significant hashrate infiltration.

**Mitigations**:
- Non-custodial payout (OCEAN/TIDES): reduces attack value (no treasury to drain)
- Reputation systems (long-term pool membership benefits)
- No known mechanism that provably prevents BWH in open pools

**ehash relevance**: ehash's tokens are pool-bound (redeemable only at issuing mint) → limits cross-pool BWH amplification. But token markets could enable short-selling pool tokens while BWH-attacking.

## Selfish Mining

**Attack**: withhold discovered blocks, release strategically to waste honest miners' work on obsolete chains.

- Profitable above **~33% hashrate** (with favorable network propagation)
- With randomized tie-breaking countermeasure: threshold rises to ~25% (still far below 50%)
- Creates **centralizing feedback loop**: rational miners join selfish coalition → coalition grows
- Optimal strategies (Sapirshtein 2015) have strictly lower thresholds than the original SM1 heuristic

**Network latency interaction**: any system adding communication overhead (like token settlement verification) could lower the profitable selfish mining threshold.

**ehash relevance**: ehash doesn't directly increase selfish mining risk (token settlement is post-share, not on critical mining path). But if ehash becomes large enough to influence block propagation timing, this matters.

## PPS/FPPS Bankruptcy Risk

**Risk**: pool operator runs out of reserves during extended unlucky streak.

- Reserve requirement: `R = B × ln(1/δ) / (2f)` (Rosenfeld)
- At 5% fee, 0.1% bankruptcy tolerance: need 69 block rewards in reserve
- At 2% fee: need 173 block rewards (~545 BTC at current subsidy)
- Buffer follows Brownian motion → guaranteed to hit any negative level given infinite time
- **Real-world examples**: several PPS pools have gone insolvent (though often from mismanagement, not pure variance)

**FPPS additional risk**: fee estimation error compounds the variance. During prolonged high-fee periods, FPPS pools overpay relative to actual; during low-fee periods, they accumulate surplus.

**ehash relevance**: ehash is NOT a PPS pool — it's TIDES-based (non-custodial, miner-bears-variance). No bankruptcy risk from the payout scheme itself. The risk shifts to: ensuring melt liquidity (Lightning channel capacity to pay out redeemed tokens).

## Lie-in-Wait Attack

**Attack**: attacker delays block submission to accumulate shares across multiple pools simultaneously.

- Maximum gain with m pools: `m × h × B / (4 × H₀)`
- Only viable for large miners (gain proportional to attacker's hashrate fraction)
- Negligible for typical participants; relevant for large mining operations or nation-state actors

## Tokenization-Specific Attack Vectors

When shares become transferable bearer tokens, new attacks emerge:

### 1. Short-Selling + BWH

- Short pool-specific tokens on secondary market
- Simultaneously BWH-attack the pool (reducing its luck)
- Profit from: share payments (honest shares submitted) + token price decline
- **Mitigation**: token non-fungibility across pools (ehash tokens are pool-bound)

### 2. Luck Arbitrage

- Buy tokens from "unlucky" pools at discount (market panic during variance)
- Tokens retain full mathematical expected value regardless of recent luck
- Not truly an "attack" but creates speculative dynamics around token pricing

### 3. Stale Share Replay

- If token issuance has latency, miners might attempt to get tokens for shares that are already stale (superseded by a new block)
- **Mitigation**: timestamp binding at issuance (TIDES timestamps at work-issue time)
- ehash: Sv2 share validation includes freshness check against current template

### 4. Difficulty Manipulation

- If tokens are denominated by difficulty, gaming the difficulty assignment benefits the miner
- Requesting artificially low difficulty → more tokens per hash (but each worth less)
- **Mitigation**: pool sets difficulty, not miner; tokens weighted by actual difficulty

### 5. Regulatory Risk: Securities Classification

- Tokenized mining shares likely trigger Howey test analysis:
  - Investment of money (buying/holding tokens) ✓
  - Common enterprise (pool mining collectively) ✓
  - Expectation of profits (token redemption value) ✓
  - Efforts of others (pool operation, block finding) ✓
- **Mitigation**: tokens represent past work (already performed), not future promises
  - ehash tokens attest to shares already submitted, not future mining output
  - Closer to "receipt for work done" than "investment contract"
  - But: window-based eligibility for future blocks muddies this distinction

## Attack Surface Summary

| Attack | Affected Schemes | ehash Risk | Mitigation |
|--------|-----------------|-----------|-----------|
| Pool hopping | Proportional, small-N PPLNS | Low (large window) | TIDES-style N=8D |
| Block withholding | All open pools | Medium (token market amplification) | Pool-bound tokens |
| Selfish mining | Network-level | Low (not on critical path) | N/A (protocol-level) |
| PPS bankruptcy | PPS, FPPS | None (not PPS) | N/A |
| Short + BWH | Token markets | Medium | Non-fungible pool-bound tokens |
| Stale replay | Token issuance | Low | Sv2 freshness validation |
| Securities risk | All share tokens | Medium-High | "Receipt for past work" framing |

## See Also

- [[mining-pool-payout-scheme-mathematics|Mining Pool Payout Scheme Mathematics]] ([Mining Pool Payout Scheme Mathematics](mining-pool-payout-scheme-mathematics.md)) — the scoring systems these attacks target
- [[share-tokenization-landscape|Share Tokenization Landscape]] ([Share Tokenization Landscape](share-tokenization-landscape.md)) — projects building in this space and their risk profiles
- [[mining-pool-ln-payout-flows|Mining-Pool Lightning Payout Flows]] ([Mining-Pool Lightning Payout Flows](mining-pool-ln-payout-flows.md)) — delivery-side risks (separate from scoring)

## Sources

- [Eyal 2015 — The Miner's Dilemma](../../raw/papers/2026-06-05-eyal-miners-dilemma-block-withholding.md)
- [Rosenfeld 2011 — Pooled Mining Reward Systems](../../raw/papers/2026-06-05-rosenfeld-pooled-mining-reward-systems.md)
- [RPPLNS — incentive compatibility](../../raw/papers/2026-06-05-rpplns-randomised-pplns.md)
- [OCEAN TIDES — anti-hopping properties](../../raw/articles/2026-06-05-ocean-tides-payout-system.md)
