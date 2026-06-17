---
title: "Rosenfeld — Analysis of Bitcoin Pooled Mining Reward Systems (2011)"
source: "https://arxiv.org/abs/1112.4980"
type: articles
ingested: 2026-06-17
tags: [mining-pool, share-probability, variable-difficulty, poisson-process, reward-systems, amplification-attack]
summary: "Foundational paper on mining pool mathematics: Poisson process model, variance analysis, variable-difficulty share scoring (Section 7.5), and the amplification attack warning for difficulty-based payout."
credibility: high
---

# Rosenfeld — Analysis of Bitcoin Pooled Mining Reward Systems

The foundational academic paper (2011) defining the mathematical framework for mining pool reward systems. Section 7.5 on variable-difficulty shares is directly relevant to tranche design.

## Key findings

### Fundamental probability model

- Each hash has probability `1/(2^32 * D)` of being a valid block at difficulty D.
- A miner with hashrate `h` mining for time `t` finds on average `ht/(2^32 * D)` blocks.
- Expected payout: `htB/(2^32*D)` where B is block reward.

### Poisson process

- Block finding when solo mining is a Poisson process with rate parameter `h/(2^32*D)`.
- The number of blocks found follows Poisson distribution with lambda = `ht/(2^32*D)`.
- Variance equals lambda; relative standard deviation = `1/sqrt(lambda)`.

### Variable difficulty shares (Section 7.5)

- Explicitly addresses multi-difficulty shares in pool scoring.
- For share difficulty `d`, the probability a share is a valid block becomes `p' = d/D`.
- Different participants CAN use different difficulties.
- "Every share should be scored based on its own difficulty."
- **Amplification attack warning**: Share difficulty must be decided BEFORE work is given, otherwise a miner can exploit by submitting at the highest matching difficulty post-hoc.

### Share-based variance

- Using shares of higher difficulty reduces server load but increases share-based variance.
- The variance per share in proportional pools is approximately `p^2 * B^2 * ln(D)`.

### Expected shares per round

- The geometric distribution with success parameter `p = 1/D` governs round length, with mean `D` shares per round.
- The process is memoryless (geometric/exponential).

## Relevance to ehash tranche design

The amplification attack (Section 7.5) is the key warning: if difficulty determines which keyset receives tokens (as in ehash tranches), the difficulty assignment MUST be committed before work is issued. SV2's SetTarget message satisfies this requirement because the pool sets target before issuing jobs. The paper's scoring rule ("every share scored based on its own difficulty") validates linear weighting; non-linear band multipliers deviate from this proven-fair approach.
