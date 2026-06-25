---
title: "Lessons Learned: Tranche Economics Under Vardiff"
type: lessons-learned
source: session
date: 2026-06-25
tags: [lessons-learned, tranche, vardiff, economics, weight, linearity, earning-curve]
lesson_count: 5
category: notes
confidence: high
summary: "Under vardiff, tranche band width controls issuance but weight alone determines the earning curve; uniform reward + geometric weight (10x/decade) achieves neutral PoW accounting; narrow bands are mechanically inflationary; the community variant only changes the weight column."
---

# Lessons Learned: Tranche Economics Under Vardiff

> Extracted from session on 2026-06-25. 5 lessons covering the economic modeling of tranche configurations under variable difficulty, derived from analyzing 8,237 real Bitaxe Gamma shares.

## Lesson 1: Under vardiff, band width only controls token count — weight controls the earning curve

**Category**: discovery
**Context**: Modeling multiple tranche configurations against real share data, comparing miner tiers from Bitaxe (1.2 TH/s) to Small Farm (2340 TH/s) under vardiff.
**Symptom**: Initial assumption was that adding more granular bands would naturally differentiate miner tiers. Instead, all "flat-reward" models (same base_reward across bands) produced nearly identical per-share earnings regardless of hashrate tier — the S21 Pro (195x hashrate) earned only 1.3x more than a Bitaxe.
**Root cause**: With vardiff, all miners submit at the same rate (~334 shares/hr). A 10x-bigger miner lands one band higher but earns the same number of tokens (same base_reward, same normalized position within band). Without weight differentiation, tranche structure is purely cosmetic under vardiff.
**Fix**: The weight field must carry the hashrate-proportionality signal. For neutral PoW: weight grows 10x per log-decade band.
**Rule**: In a vardiff system with log-decade bands, `base_reward` controls supply volume and `weight` controls the economic curve. Confusing which lever does what leads to accidentally redistributive or accidentally flat tokenomics.

## Lesson 2: Narrower bands are mechanically inflationary — the denominator effect

**Category**: pattern
**Context**: Comparing current config (Iron band [1e-10, 1e-7), reward=100) against split bands ([1e-10, 1e-9), reward=100).
**Symptom**: Same share at ratio 5e-10 earns 1 ehash in the wide band but 44 ehash in the narrow band — 44x more issuance for identical work.
**Root cause**: The normalized-delta formula `amount = ((ratio - floor) / (ceiling - floor)) * base_reward`. When ceiling-floor shrinks by 100x, the normalized value grows 100x. A share that was 0.0004 of the wide band becomes 0.44 of the narrow band.
**Fix**: When splitting bands, reduce base_reward proportionally to band width to maintain issuance-neutrality. Or accept the inflation as a deliberate UX choice and document it.
**Rule**: Halving a tranche's band width doubles its per-share issuance at any given difficulty ratio, holding base_reward constant. Splitting bands without adjusting reward is an implicit monetary policy decision.

## Lesson 3: For neutral PoW accounting, the formula is uniform reward + 10x weight per decade

**Category**: discovery
**Context**: Trying to derive a tranche config where hashrate is directly proportional to economic value (1x hash = 1x value).
**Symptom**: All tested configs with varying base_reward produced non-linear earning curves — either diminishing (punishing big miners) or compounding (punishing small miners).
**Root cause**: Under vardiff, 10x hashrate shifts the miner up exactly one log-decade band. Same normalized position means same token count. For linearity, the economic multiplier (weight) must exactly compensate: 10x per band.
**Fix**: Set all bands to the same base_reward (e.g., 50) and weight = 10^band_index. This produces efficiency ~0.8-1.0 across the realistic miner range.
**Rule**: In a log-decade tranche system under vardiff, neutral PoW accounting requires `weight_N = 10 * weight_{N-1}` with uniform base_reward. Any other weight curve implies a political choice about who benefits per unit of hashwork.

## Lesson 4: The community variant is a single-column change — weight=3^N instead of 10^N

**Category**: pattern
**Context**: After deriving the linear model, annotating how to create a "community mining" variant that favors small miners.
**Symptom**: N/A (design comparison, not error)
**Root cause**: The entire economic character of the system lives in the weight progression. Band structure, base_reward, normalized-delta formula — all identical between linear and community models.
**Fix**: For diminishing returns: weight = 3^N per band. Effect: 10x hashrate -> ~3x economic value. A Small Farm (1950x hashrate) earns only ~25x vs Bitaxe instead of ~400x.
**Rule**: The weight growth rate per band IS the economic policy lever. 10^N = neutral, 3^N = community/redistributive, 30^N = whale-favoring. Same infrastructure, different social contracts.

## Lesson 5: Multi-decade catch-all bands break linearity for miners who land in them

**Category**: gotcha
**Context**: The proposed config has Gold=[1e-7, 1e-4) spanning 3 decades and Firstfruit=[1e-4, 1.0) spanning 4 decades. Efficiency analysis showed the Small Farm (1950x) achieving only 0.206 efficiency — well below the ~0.8 of single-decade bands.
**Symptom**: Linear model efficiency degrades from 0.85 (single-decade bands) to 0.2 (multi-decade upper bands) for the largest miners.
**Root cause**: A 3-decade-wide band means a miner at its floor (just entered) has normalized=0.0 and earns minimum, but a miner 10x bigger is still in the same band with normalized=0.01 — they should be worth 10x more but only earn marginally more tokens with the same weight.
**Fix**: For perfect linearity, every band must be exactly one decade wide. The upper bands are intentionally wide as catch-alls (nobody regularly mines there), so the imperfection is acceptable. If large operations join, split Gold/Firstfruit into single-decade bands.
**Rule**: Multi-decade bands in a log-scale tranche system compress the earning curve for any miner whose entire ratio distribution fits within that one oversized band. Keep bands to one decade each wherever linearity matters.
