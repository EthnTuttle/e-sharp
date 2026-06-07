---
title: "RPPLNS: Pay-per-last-N-shares with a Randomised Twist"
source: "https://arxiv.org/abs/2102.07681"
type: papers
ingested: 2026-06-05
tags: [RPPLNS, PPLNS, incentive-compatibility, game-theory, pool-hopping, randomization, mechanism-design]
summary: "2021 peer-reviewed paper introducing randomized PPLNS that simplifies game-theoretic analysis while preserving fairness and hopping-proofness. Proves honest mining is dominant strategy. State-space reduction from m^N to O(N^m) enables tractable formal verification. Critical for tokenized share systems needing provable incentive guarantees."
credibility: high
---

# RPPLNS: Pay-per-last-N-shares with a Randomised Twist (2021)

> Lazos, Marmolejo-Cossio, Zhou, Katz. The most rigorous modern treatment of incentive-compatible pool reward design. Directly relevant to any tokenized share system needing formal guarantees.

## Mechanism

- Replaces PPLNS's deterministic queue with a **randomized "bag"** of N shares
- When a new share arrives: it displaces a randomly chosen existing share
  - Probability of displacing miner j's share: `s_j / N` (proportional to j's share count)
- When a block is found: reward distributed proportionally to shares currently in the bag
- The randomization is the key innovation — it makes analysis tractable while preserving economic properties

## Fairness Theorem

- Expected per-turn reward = `α/D` (matches solo mining expected value)
  - α = miner's fraction of total pool hashrate
  - D = network difficulty
- Variance = `1/D² * (α - α²) + α/(N*D)`
  - First term: inherent mining variance (unavoidable)
  - Second term: pool-specific variance (decreases with N)
- As N → ∞, variance approaches solo mining floor

## Pool-Hop-Proof (Theorem 3)

- Expected reward = `A₁/D₁ + A₂/D₂ + α*T`
  - Completely **independent of how mining time is partitioned** across pools
  - A₁, A₂ = shares submitted to different pools
  - D₁, D₂ = respective pool difficulties
- This means: no allocation of hashrate across pools/time can beat honest mining
- Strongest formal hopping-resistance result in the literature

## State Space Reduction (Theorem 2)

- Standard PPLNS: state space = `m^N` (m miners, N window size) — intractable for formal analysis
- RPPLNS: state space = `O(N^m)` — exponentially smaller
- This is why randomization matters: it enables tractable game-theoretic proofs that were impossible for deterministic PPLNS
- Can computationally verify that honest mining dominates all strategies up to F ≤ 0.35 pool ownership (tested with k=150 dynamic programming iterations)

## Implications for Tokenized Shares

- If shares are ecash tokens (transferable), new strategic behaviors emerge:
  - Buying tokens from other miners to inflate bag presence
  - Selling tokens before block discovery to reduce risk
  - These are NOT covered by RPPLNS proofs (which assume non-transferable shares)
- Key open question: does token transferability break the hopping-proof property?
  - If tokens can be acquired without mining → the "efforts of others" dimension opens
  - RPPLNS proofs hold only when share acquisition requires mining at rate α

## Comparison to Deterministic PPLNS

| Property | PPLNS | RPPLNS |
|----------|-------|--------|
| Fairness | Yes (asymptotic) | Yes (exact, per-turn) |
| Hopping resistance | Large N required | Provably hop-proof any N |
| Formal tractability | Intractable (m^N states) | Tractable (N^m states) |
| Variance | pB²/N | Similar (slightly higher constant) |
| Implementation complexity | Simple queue | Random displacement (needs entropy) |

## Sources

- https://arxiv.org/abs/2102.07681
- https://ar5iv.labs.arxiv.org/html/2102.07681
