---
title: "DMND Pool SLICE Payout Scheme — MEV-Aware PPLNS"
source: "https://blog.dmnd.work/understanding-slice-pplns-jd/"
type: articles
ingested: 2026-06-05
tags: [DMND, SLICE, PPLNS, MEV, MMEV, job-declaration, transaction-fees, demand-response, payout-scheme]
summary: "SLICE separates block subsidy (distributed by hashrate proportion) from transaction fees (distributed by hashrate AND financial value of work via Job Declarator). Uses 8-block rolling window with dynamic time-based slices that terminate on fee threshold changes. Addresses temporal unfairness in standard PPLNS where earlier shares miss fee growth."
credibility: medium
---

# DMND Pool SLICE Payout Scheme

> A novel PPLNS variant from DMND (Demand) Pool that explicitly accounts for MEV-style fee dynamics in share valuation. Designed for demand-response mining where miners may power up/down based on energy market conditions.

## Core Innovation: Separating Subsidy from Fees

Standard PPLNS/TIDES: full block reward (subsidy + fees) distributed proportionally by hashrate share in window.

**SLICE**: splits the reward into two streams:
1. **Block subsidy**: distributed by hashrate proportion (same as TIDES)
2. **Transaction fees**: distributed by hashrate AND **financial value of work** contributed via Job Declaration

This means: miners who construct more valuable block templates earn more of the fee component.

## Dynamic Slices

- Uses **8-block rolling window** (same as TIDES) but subdivides into dynamic time-based "slices"
- A new slice terminates when:
  - A new block is found, OR
  - Maximum mempool fees increase by threshold X (configurable)
- Shares within a slice are valued against the **Maximum Mempool Extractable Value (MMEV)** at that slice's creation time
- This normalizes shares to fee potential at time of mining, not time of block discovery

## Temporal Fairness Problem

In standard PPLNS:
- Miner A mines for 10 minutes when mempool fees are low → contributes shares
- Mempool fees spike → Miner B mines for 10 minutes at high fees
- Block found → both get proportional share of full reward (subsidy + high fees)
- **Miner A** received a windfall they didn't "earn" (mined when fees were low)
- **Miner B** is diluted by shares that contributed when fee potential was lower

SLICE addresses this by valuing shares at their MMEV-at-creation-time, so late shares during fee spikes are weighted proportionally higher.

## Share Difficulty Normalization

- All shares valued at **pool-set difficulty** (not actual share difficulty)
- This prevents lucky miners finding high-difficulty shares from dominating the lookback window
- Contrast with TIDES: share_weight = share_difficulty (variable-difficulty accounting)
- DMND's choice: normalize to prevent a lucky block-finder's shares from displacing many low-difficulty shares in the window

## Demand-Response Mining

- Designed for miners who power up/down based on electricity cost signals
- Shares remain eligible for **~8 blocks on average** after submission
- Miners powering down during peak demand still collect earnings from pre-shutdown contributions
- No penalty for intermittent mining (unlike TIDES ramp-up period for new miners)

## Job Declaration Integration

- Miners using Sv2 Job Declaration construct their own block templates
- SLICE rewards miners proportionally to the fee value of their declared template
- Creates an incentive to build optimal templates (compete on fee selection quality)
- Without JD: pool constructs templates, fees distributed equally (like TIDES)

## Comparison to TIDES

| Property | TIDES | SLICE |
|----------|-------|-------|
| Window | 8D shares (continuous) | 8 blocks (sliced) |
| Fee distribution | Proportional to hashrate | Proportional to hashrate × template value |
| Temporal fairness | None (all shares equal in window) | Yes (MMEV normalization per slice) |
| Share weighting | Variable difficulty (share_weight = difficulty) | Fixed pool difficulty |
| Demand-response friendly | No (ramp-up penalty) | Yes (no entry/exit penalty) |
| JD incentive | 50% fee discount | Direct fee-value reward |
| Hopping resistance | Very high (large window) | High (multi-block window) |

## Relevance to ehash

- ehash's difficulty-tranche keysets map naturally to SLICE's concept: different denominations represent different difficulty levels
- SLICE's MMEV normalization could be represented as keyset-level metadata: tokens issued during high-fee slices carry different redemption expectations
- The demand-response friendliness aligns with ehash's pool/solo dual-mode: miners can switch modes without losing share eligibility
- JD integration is already part of ehash's architecture (via ehash-jdc)

## Sources

- https://blog.dmnd.work/understanding-slice-pplns-jd/
- https://blog.dmnd.work/slice-making-pplns-work-for-demand-response/
