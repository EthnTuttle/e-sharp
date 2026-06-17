---
title: "Chang (2020) — Share Withholding Attack in Blockchain Mining"
source: "https://arxiv.org/abs/2008.13317"
type: articles
ingested: 2026-06-17
tags: [share-withholding, SWH, block-withholding, BWH, attack, game-theory, mining-pool]
summary: "Defines Share Withholding (SWH) as distinct from Block Withholding: selectively withholding high-difficulty shares to skew pool payouts; yields 1-4x uplift over standard BWH when combined with other attacks."
credibility: high
---

# Chang (2020) — Share Withholding Attack in Blockchain Mining

Academic paper (arxiv 2008.13317) establishing Share Withholding as a distinct attack class targeting difficulty-based discrimination in mining pools.

## Key findings

### SWH definition

- Withholds shares selectively (not just full blocks) to increase the attacker's reward payout within the pool.
- Exploits "information about the impending block submission timing, challenging the popularly established assumption that the block submission time is completely random."
- "SWH in conjunction with block withholding yield unfair reward advantage at the expense of protocol-complying victim miners."

### Attack variants (from EmergentMind catalog)

- **Standard SWH**: Selectively withhold high-difficulty shares, skewing pool payouts
- **Power-Adjusting Withholding (PAW)**: Infiltration fraction dynamically tuned to optimize revenue
- **Fork After Withholding (FAW)**: Yields 1-4x uplift over standard BWA
- Nash equilibrium: mutual attack leads to "strictly diminished rewards for all attacking pools" (Prisoner's Dilemma)
- Optimal attacker resource split at beta=0.5 produces "11% revenue drop in a 20% hash attacking pool, corresponding to a 6.25% gain for the attacker"

### Game-theoretic implications

- Builds on BWH but targets individual shares rather than complete blocks
- The economic value of SWH scales with the reward difference between share types
- In a tiered system with multipliers, SWH becomes more powerful because withholding high-tier shares has amplified impact on reward distortion

## Relevance to ehash tranche design

If shares in tier-5 (highest difficulty) earn a 32x multiplier while tier-1 earns 1x, then withholding a tier-5 share has 32x the distortion impact compared to withholding a tier-1 share. This amplification makes SWH attacks more attractive in banded systems than in linear-weighting systems. Mitigation: ehash's delta-from-floor formula (which pays proportional to work above the band floor rather than a flat multiplier) reduces but does not eliminate this amplification.
