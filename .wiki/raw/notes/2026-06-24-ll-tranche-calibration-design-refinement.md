---
title: "Lessons Learned: Tranche Calibration Design Refinement"
type: lessons-learned
source: session
date: 2026-06-24
tags: [lessons-learned, tranche, calibration, normalized-delta, dos-prevention, sub-floor]
lesson_count: 3
category: notes
confidence: high
summary: "Normalized-delta formula solves base_reward scaling; two-layer floor (SV2 + mint sub-floor accumulator) prevents DoS without excluding small miners; ratio bands are inherently difficulty-adjustment-safe."
---

# Lessons Learned: Tranche Calibration Design Refinement

> Extracted from session on 2026-06-24. 3 lessons covering design refinements to the tranche issuance formula after initial calibration diagnosis.

## Lesson 1: Normalize delta within band to avoid DB-bloating base_reward values

**Category**: correction
**Context**: After determining bands need log-scale boundaries (e.g., [1e-10, 1e-7)), the raw delta-from-floor formula required base_reward ~1e11 to produce meaningful integers from deltas of ~1e-11.
**Symptom**: Proposed base_reward of 10,000,000,000 to make the formula work — would produce nominally huge token amounts burdening the DB.
**Root cause**: The delta-from-floor formula `amount = (ratio - floor) * base_reward` couples base_reward magnitude to the inverse of the expected delta. When bands span 3 orders of magnitude at tiny absolute values, base_reward explodes.
**Fix**: Normalize the delta: `normalized = (ratio - floor) / (ceiling - floor)` produces [0.0, 1.0), then `amount = (normalized * base_reward).round().max(1)`. Now base_reward directly means "max tokens per share in this band" — e.g., 100 for Iron, 50 for Bronze, 25 for Silver, 10 for Gold.
**Rule**: When a multiplicative formula requires one operand to be astronomically large to compensate for the other being astronomically small, normalize the small operand into [0, 1] first. This keeps all configured values human-readable and DB-friendly.

## Lesson 2: Two-layer floor architecture — SV2 rejects spam, mint accumulates small miners

**Category**: discovery
**Context**: User identified that floor=0 in Iron tranche enables CPU miner DoS (flooding connections with trivial shares). But setting the floor too high would exclude legitimate small miners (BitAxe, Nerdminers).
**Symptom**: N/A (design discussion, not a runtime error)
**Root cause**: A single floor serves two conflicting purposes: (1) DoS prevention at the connection level, and (2) economic minimum for issuance. These have different optimal thresholds.
**Fix**: Separate into two configurable layers: (1) SV2 `min_channel_difficulty` — hard reject at connection time, set very low (just blocks scripts/fake miners), and (2) Mint `iron_floor_ratio` — shares below this don't earn tokens immediately but accumulate in the existing `SubFloorAccumulator` (epoch.rs) until crossing the threshold, then flush as a proper issuance. BitAxe Gamma at ~330 shares/hr with avg ratio ~1.5e-10 would flush roughly every ~3 shares if iron_floor is 1e-10.
**Rule**: When a threshold serves both security (reject bad actors) and economics (minimum viable unit), split it into two independently configurable layers. The security layer rejects; the economic layer accumulates and batches.

## Lesson 3: Ratio-based bands are inherently difficulty-adjustment-safe

**Category**: discovery
**Context**: Evaluating whether log-scale ratio bands [1e-10, 1e-7, 1e-4, 1e-1, 10.0] would break across network difficulty retargets.
**Symptom**: N/A (design validation)
**Root cause**: Vardiff is hashrate-proportional: `channel_diff = hashrate * seconds_per_share / 2^32`. It does NOT depend on network difficulty. When network difficulty adjusts +5%, all miners' ratios (share_diff / network_diff) drop by 5% — but each band spans 3 orders of magnitude (1000x). A 5% shift is invisible within a band. It would take ~9 years of sustained 3%/adjustment growth to drift across one entire band.
**Fix**: No fix needed — the architecture is correct. Ratio-based bands with 3-OOM width are effectively adjustment-proof. Only a miner near the boundary of a band (within ~5% of a floor/ceiling) could shift tiers on a retarget, and even then it's a natural consequence of the network growing.
**Rule**: When using ratio-based (value / moving_reference) bands, each band should span at least 2-3 orders of magnitude to be robust against the reference value's periodic adjustments. The band width determines how many adjustment cycles before recalibration is needed.
