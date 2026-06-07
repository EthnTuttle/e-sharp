---
title: "OCEAN TIDES Payout System — Technical Documentation"
source: "https://ocean.xyz/docs/tides"
type: articles
ingested: 2026-06-05
tags: [ocean, TIDES, PPLNS, payout-scheme, non-custodial, coinbase, anti-hopping, share-window]
summary: "TIDES (Transparent Index of Distinct Extended Shares) is OCEAN's production PPLNS variant. Window = 8x network difficulty in shares, non-custodial coinbase payouts, per-share granularity, anti-hopping via timestamp-at-issue. The closest production model to what ehash tokenizes."
credibility: high
---

# OCEAN TIDES Payout System

> TIDES = Transparent Index of Distinct Extended Shares. Production PPLNS implementation running on OCEAN pool since 2023. The scoring model that hashpool and ehash build their ecash tokenization upon.

## Window Mechanics

- **Window size**: 8x current network difficulty worth of shares
  - At difficulty ~139T, this is ~1.1 quadrillion shares in the window
  - Each share has **99.97% probability** of being rewarded at least once
  - Average share receives ~8 payouts before exiting the window
- **Share counting**: each proof counts as shares equal to its target difficulty
  - A share at difficulty 1000 = 1000 shares in the window
  - This is variable-difficulty share accounting: `share_weight = share_difficulty`
- **Chronological log**: shares ordered by receipt time, never removed from the log
  - Window boundary shifts with difficulty adjustments
  - When network difficulty increases → older shares re-enter the window
  - When network difficulty decreases → older shares exit the window
  - Window recalculated at each block discovery using that block's actual network difficulty
- **N = 8D in Rosenfeld's framework**: TIDES is a specific calibration of PPLNS with very large N

## Payout Distribution

- Full block reward (subsidy + transaction fees) distributed proportionally
- Each miner's share of the reward = their difficulty-weighted contribution within the window / total difficulty in window
- Payouts encoded directly into the block's **coinbase transaction** (generation TX)
  - Non-custodial: no pool treasury, no withdrawal process
  - Work issued to miners is tagged with the current share log position
  - Pre-calculated generation transaction included with work templates
- TIDES vs traditional PPLNS: "TIDES is what PPLNS was originally supposed to be"
  - Most PPLNS pools lose resolution through shift-based tallying
  - Or use extremely small N values (making hopping viable)
  - TIDES maintains complete per-share historical resolution

## Anti-Hopping Properties

- Shares persist across multiple block rewards → no "round boundary" to exploit
- Timestamps from when work was **issued** (not submitted) prevent temporal delay strategies
- New miners experience a **ramp-up period** before reaching full expected earnings
  - Deliberate anti-hopping feature: shares must fill the window before full proportional payout
  - Honest long-term miners reach steady-state; hoppers cannot game the entry
- No round resets — the share log is continuous and infinite

## Fee Structure

- Fee rate flags attach **per-share at submission time**
- Different shares can carry different fee rates:
  - Standard: 2%
  - DATUM protocol (miner constructs own block template): 1%
  - This incentivizes decentralization of block template construction
- Fee applied at payout: miner's proportional reward is reduced by their per-share fee rate

## Anti-Withholding

- Share log is fully transparent and auditable
- Work allocation timestamping prevents strategic delay of share submission
- Block withholding remains theoretically possible (inherent to all pools) but economically irrational given the continuous payout structure

## Comparison to Other Schemes

| Property | TIDES | Traditional PPLNS | PPS/FPPS |
|----------|-------|-------------------|----------|
| Window | 8D shares | Varies (often small) | N/A (immediate) |
| Custodial | No (coinbase direct) | Yes (pool treasury) | Yes (pool treasury) |
| Fee risk | None (miner bears variance) | None | Pool bears all variance |
| Hopping resistance | Very high (large N + continuous) | Varies with N | Immune (deterministic) |
| Fee inclusion | Full (actual per-block) | Full (actual per-block) | Smoothed (24-48hr avg) |
| Miner variance | Low (8 expected payouts/share) | Medium-High | Zero |

## Relevance to ehash

TIDES is the base scoring model that ehash tokenizes. Key mappings:
- TIDES share → ehash ecash token (denomination = difficulty weight)
- TIDES window → ehash keyset lifecycle (shares eligible across multiple blocks)
- TIDES coinbase payout → ehash melt flow (tokens redeemed for Lightning sats)
- TIDES fee flags → ehash could support per-token fee tagging via keyset metadata

The key addition ehash provides over TIDES: **bearer transferability**. TIDES shares are non-transferable accounting entries; ehash tokens are bearer ecash that can be traded, swapped, or settled independently of the pool.

## Sources

- https://ocean.xyz/docs/tides
