---
title: "The Miner's Dilemma — Block Withholding Attacks Between Pools"
source: "https://arxiv.org/abs/1411.7099"
type: papers
ingested: 2026-06-05
tags: [block-withholding, BWH, game-theory, prisoners-dilemma, pool-attacks, mining-security, nash-equilibrium]
summary: "2015 paper proving that NOT attacking competing pools is not a Nash equilibrium — individual pools always have incentive to infiltrate others via block withholding. When both attack, a tragedy-of-the-commons emerges where both earn less. Current cooperative equilibrium is maintained by reputation, not mechanism design. Critical for understanding attack surface of tokenized share systems."
credibility: high
---

# The Miner's Dilemma (Eyal, 2015)

> Formalizes the block withholding attack (BWH) between pools and proves the current non-attack equilibrium is fragile. Directly relevant to any system where shares can be transferred between pools or where token markets create new incentive vectors for strategic behavior.

## Block Withholding Attack (BWH)

- **Mechanism**: Pool A sends miners to infiltrate Pool B as regular participants
- Infiltrators submit **partial proofs of work** (valid shares) but **never submit full block solutions**
- Infiltrators earn proportional reward from Pool B (for shares submitted)
- Pool B never finds blocks from infiltrator work → reduced revenue
- Pool A gains: revenue from B's payouts to infiltrators + B's reduced competition

## Game-Theoretic Results

### Not Attacking is NOT a Nash Equilibrium (Theorem)

- Given two pools of equal size: each has unilateral incentive to deviate and attack
- Expected gain from attacking: `R_attack > R_honest` for any pool size > 0
- This means: the current state where pools don't attack each other is **not stable** in game-theoretic terms

### Tragedy of the Commons

- When both pools attack each other simultaneously:
  - Both earn **less** than if neither attacked
  - Neither can unilaterally stop (stopping while other attacks is even worse)
- This is the classic **prisoner's dilemma** / iterated PD structure
- Cooperative equilibrium (both not attacking) is maintained by:
  - Reputation effects (detected attacks destroy trust)
  - Monitoring difficulty (hard to prove BWH is happening)
  - Repeated game dynamics (pools interact indefinitely)

### Asymmetric Pools

- Larger pools have greater incentive to attack smaller pools
- Smaller pools have less to gain from attacking (proportional to hashrate ratio)
- Attack detection is easier for smaller victims (more noticeable luck variance)

## Current State

- "Active Bitcoin pools apparently choose not to attack" — cooperative equilibrium holds
- This equilibrium is maintained by **reputation**, not mechanism design
- No current pool payout scheme is inherently BWH-resistant
- OCEAN's non-custodial model partially mitigates: since payouts come from coinbase directly, there's no treasury to drain via BWH. But the attack still reduces pool block discovery rate.

## Implications for Tokenized Shares

1. **Token transferability creates new BWH vectors**:
   - An attacker could buy share tokens from honest miners, accumulating claims without actually mining
   - Or: mine honestly at one pool, sell tokens, buy tokens from a victim pool being BWH-attacked at a discount
   
2. **Token markets as attack amplifiers**:
   - If share tokens are tradeable, attackers can short a pool's tokens while BWH-attacking it
   - Profit from both: share payments (honest shares) + token price decline (from reduced pool luck)

3. **Detection via token market signals**:
   - Unusual token selling patterns before luck drops could signal incoming BWH
   - Market price of pool-specific tokens = real-time estimate of pool health/luck

4. **Mitigation approaches**:
   - Non-transferable tokens (eliminates vector but loses liquidity benefit)
   - Time-locked transfers (tokens can't be sold for N blocks after issuance)
   - Pool-bound tokens (tokens only redeemable at issuing pool — ehash's current model)

## Related Attacks

### Selfish Mining (Eyal & Sirer, 2013)
- Withhold discovered blocks and release strategically to waste honest miners' work
- Profitable above ~33% hashrate (25% with network propagation advantage)
- Creates centralizing feedback loop: rational miners join selfish mining coalition

### Optimal Selfish Mining (Sapirshtein et al., 2015)
- Algorithmically-found optimal strategies have strictly LOWER threshold than SM1
- Network latency further lowers barriers
- Any system adding communication overhead (like token settlement) could lower the profitable threshold

## Sources

- https://arxiv.org/abs/1411.7099
- Related: https://arxiv.org/abs/1311.0243 (Selfish Mining)
- Related: https://arxiv.org/abs/1507.06183 (Optimal Selfish Mining)
