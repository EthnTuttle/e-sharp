---
title: "Lessons Learned: Tranche Difficulty Band Calibration"
type: lessons-learned
source: session
date: 2026-06-24
tags: [lessons-learned, tranche, calibration, difficulty-ratio, bitaxe, issuance]
lesson_count: 3
category: notes
confidence: high
summary: "Current tranche config boundaries are impossibly high for any real miner; ratio-based system is correct but needs log-scale bands with ceiling=1.0 (block-found) as the top tier."
---

# Lessons Learned: Tranche Difficulty Band Calibration

> Extracted from session on 2026-06-24. 3 lessons covering tranche boundary miscalibration diagnosis and the correct design for network-relative difficulty bands.

## Lesson 1: Tranche boundaries must match actual difficulty_ratio magnitudes

**Category**: discovery
**Context**: BitAxe Gamma mining overnight, reporting Iron level. Ran analyze-logs.sh and analyze-issuance.sh to diagnose.
**Symptom**: 100% of 8,237 shares over 24.6h earned exactly 1 ehash (the minimum floor). All shares in tranche 0.
**Root cause**: Config had tranche boundaries at [0, 2.0), [2.0, 8.0), [8.0, 20.0), etc. The difficulty_ratio (share_diff / network_diff) for a BitAxe Gamma at ~1.2 TH/s against ~125T network is approximately 1.6e-11. The max ratio seen in 24h was 4.5e-8. A ratio of 2.0 would mean producing a share 2x harder than the entire network — effectively impossible without finding a block.
**Fix**: Recalibrate boundaries to log-scale ranges spanning the actual ratio space (1e-12 to 1.0).
**Rule**: When using ratio-based tranche boundaries (share_diff / network_diff), the boundaries must span the actual magnitude range of the metric. For difficulty ratios, this means log-scale bands in the 1e-11 to 1.0 range, not linear bands above 1.0.

## Lesson 2: Ratio-based bands are correct (not absolute), but top tier must be ratio >= 1.0

**Category**: correction
**Context**: Wiki article recommends absolute difficulty bands (u64). User corrected: absolute bands don't adjust with network difficulty retargets. Ratio-based is the right coordinate system — it just needs correct calibration.
**Symptom**: Wiki recommends absolute bands but this creates a recalibration problem every difficulty adjustment period.
**Root cause**: The advantage of ratio = share_diff / network_diff is that it automatically adjusts when network difficulty changes. All miners' ratios shift proportionally with retargets. The correct design anchors the TOP tier at ratio >= 1.0 (block-found / network-difficulty-equivalent) and tiers down from there.
**Fix**: Keep f64 ratio-based TrancheConfig but set ceiling of top tranche at infinity (or very large) with floor at 1.0. Sub-tiers use log-scale bands below 1.0.
**Rule**: Ratio-based (share_diff / network_diff) tranche boundaries are self-adjusting across difficulty periods. The anchor point is ratio=1.0 (network difficulty itself) as the top tier, with log-scale sub-tiers below. Absolute difficulty bands require periodic manual recalibration.

## Lesson 3: The delta-from-floor formula produces floor(1) for all shares when bands are too wide

**Category**: gotcha
**Context**: Investigating why every share earned exactly 1 ehash despite base_reward=100.
**Symptom**: `amount = delta * base_reward = 1.6e-11 * 100 = 1.6e-9`, rounded to 0, floored to 1.
**Root cause**: The issuance formula `amount = (difficulty_ratio - tranche.floor) * base_reward` with `.max(1)` means that when the band width dwarfs the actual delta (floor=0.0, ratio=1.6e-11, base_reward=100), every share earns the minimum 1 regardless of its actual difficulty. The formula works correctly only when base_reward is calibrated to the expected delta magnitude within the band.
**Fix**: With properly calibrated bands (e.g., Iron: [0, 1e-9) for ratios), base_reward must be set so that typical deltas within the band produce meaningful integer token amounts. For Iron with deltas ~1e-11, base_reward needs to be ~1e11 to produce meaningful differentiation.
**Rule**: The delta-from-floor formula requires base_reward to be inversely proportional to the expected delta magnitude within each band. If base_reward * typical_delta << 1, all shares collapse to the minimum floor amount regardless of their actual work.
