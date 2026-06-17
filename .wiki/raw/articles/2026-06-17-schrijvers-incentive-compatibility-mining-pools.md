---
title: "Schrijvers, Bonneau, Boneh & Roughgarden — Incentive Compatibility of Bitcoin Mining Pool Reward Functions (FC 2016)"
source: "https://fc16.ifca.ai/preproceedings/28_Schrijvers.pdf"
type: articles
ingested: 2026-06-17
tags: [incentive-compatibility, game-theory, PPLNS, proportional, mining-pool, reward-functions]
summary: "Game-theoretic proof that proportional payout is NOT incentive-compatible while PPLNS IS; formal throughput-maximization model; budget balance constraint for reward division."
credibility: high
---

# Schrijvers et al. — Incentive Compatibility of Bitcoin Mining Pool Reward Functions

Published at Financial Cryptography 2016. Provides the formal game-theoretic framework for evaluating whether pool reward schemes create perverse incentives.

## Key findings

### Formal model

- Exponential inter-share time: "The time it takes for a miner to find a share is an exponentially distributed random variable with parameter alpha_i; hence in expectation it takes time 1/alpha_i to find a share."
- Each share is a full solution with probability `1/D`.
- Miner i maximizes throughput: `lim_{t->inf} sum_{j=1}^T R_i(b_j) / t` where T is rounds completed and b_j is shares per round.

### Proportional payments are NOT incentive-compatible

- In their game-theoretic model, simple proportional allocation creates incentives for strategic behavior.
- Relevant because simple proportional-to-difficulty-band allocation may create perverse incentives in a tranche system.

### PPLNS IS incentive-compatible

- In their more general model, PPLNS (which scores by share count, with variable-difficulty shares counting proportionally) is proven incentive-compatible.
- Relevant for ehash's TIDES-like share window approach.

### Budget balance constraint

- A reward function must satisfy `sum_i R_i(b) = 1` (exact division of reward).
- For tranche design: total token issuance across all bands must sum to a coherent whole.

## Relevance to ehash tranche design

The key implication: any tranche multiplier system must be evaluated against these incentive-compatibility criteria. If band multipliers create situations where miners can increase expected revenue by deviating from honest mining (e.g., requesting difficulty near a band boundary), the system fails the Schrijvers test. PPLNS-style linear weighting passes; step-function bands need separate proof.
