---
title: "SV2 Target-Hashrate Conversion Functions (channels-sv2/src/target.rs)"
source: "/home/radio/code/e-sharp/forks/stratum/sv2/channels-sv2/src/target.rs"
type: articles
ingested: 2026-06-17
tags: [sv2, target, hashrate, vardiff, share-probability, negative-hypergeometric, formula]
summary: "Core SV2 target/hashrate formulas: t=(2^256-s*h)/(s*h+1), inverse h=(2^256-t)/(s*(t+1)), expected_hashes=(2^256-t)/(t+1); vardiff hysteresis thresholds."
credibility: high
---

# SV2 Target-Hashrate Conversion Functions

Local codebase analysis of the SV2 reference implementation's target.rs and vardiff/classic.rs. These formulas are directly used by ehash.

## Key findings

### Core target formula

```
target = (2^256 - s*h) / (s*h + 1)
```

Where `h` = hashrate (H/s), `s` = seconds between shares (60 / shares_per_min). Derived from negative hypergeometric distribution modeling.

### Inverse formula (hashrate from target)

```
hashrate = (2^256 - t) / (s * (t + 1))
```

Recovers hashrate from observed target and share rate.

### Share probability model

Expected hashes before finding a share below target `t`:
```
expected_hashes = (2^256 - t) / (t + 1)
```

This is equivalent to the simplified `D * 2^32` formula when using pdiff difficulty.

### Vardiff implementation (classic.rs)

Monitors realized share rate, compares to expected rate, and triggers hashrate/target recalculation with hysteresis thresholds:
- 100% deviation: immediate adjustment
- 60% deviation: 60s minimum interval
- 50% deviation: 120s minimum interval
- 45% deviation: 180s minimum interval
- 30% deviation: 240s minimum interval
- 15% deviation: 300s minimum interval

### Mathematical verification

The authors verified their formula against Bitcoin's actual blocks: with global hashrate as `h`, `s = 600`, and network target as `t`, the equation `s*h = (2^256-t)/(t+1)` holds to the first two significant digits.

### SV2 protocol semantics

- `OpenStandardMiningChannel` includes `nominal_hash_rate` (f32, H/s) and `max_target` (U256)
- Pool responds with initial `target` via `SetTarget` message
- `SetTarget` can adjust difficulty per-channel at any time
- Group channels: SetTarget applies to all member channels simultaneously
- `new_shares_sum` in SubmitShares.Success: sum of difficulty of shares acknowledged (linear accounting)

## Relevance to ehash tranche design

This IS the protocol layer ehash uses. The formula `expected_hashes = (2^256-t)/(t+1)` determines share rates at any target level. For tranche calibration, the simplified form `shares_per_second = hashrate / (difficulty * 2^32)` is sufficient since pool difficulties are many orders of magnitude below 2^224.
