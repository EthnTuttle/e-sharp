---
title: "OCEAN DATUM Gateway — Vardiff Implementation (datum_stratum.c)"
source: "https://github.com/OCEAN-xyz/datum_gateway/blob/master/src/datum_stratum.c"
type: articles
ingested: 2026-06-17
tags: [ocean, datum, vardiff, difficulty-floor, power-of-two, nicehash, bitaxe, production-pool]
summary: "Production vardiff implementation from OCEAN's DATUM gateway: 16384 minimum floor, 8 shares/min target, power-of-2 rounding, NiceHash special-case (524288 forced), Bitaxe fingerprinting."
credibility: high
---

# OCEAN DATUM Gateway — Vardiff Implementation

Source code analysis of datum_stratum.c and datum_conf.c from OCEAN's DATUM gateway. This is the only fully-inspectable production pool vardiff implementation.

## Key findings

### Configuration defaults

- `vardiff_min = 16384` (must be power of 2; "suggest at least 1024, but more likely 32768")
- `vardiff_target_shares_min = 8` (8 shares per minute target rate)
- `override_vardiff_min` applies only to DATUM-protocol (JD) jobs, separate from stratum minimum

### Adjustment algorithm

- **Quick diff**: After 8 shares, if miner is 8x faster than target, immediate 4x+ bump upward
- **Downward**: Halve diff if ms_per_share > 2x target, or if 60s passes with zero shares
- **Upward**: Double diff if ms_per_share < 0.5x target (requires 16+ shares minimum)
- **All difficulties are powers of 2** (`roundDownToPowerOfTwo_64`)

### Special cases

- **NiceHash**: Forced minimum diff = 524,288 (hardcoded in fingerprint detection)
- **Bitaxe**: Recognized by user-agent "bitaxe", given `coinbase_selection=3` (RESPECTABLE size), but NO special difficulty floor

### Critical finding for Bitaxe

DATUM's minimum floor of 16384 means a Bitaxe (500 GH/s) can only achieve ~0.43 shares/min (1 share every 2.3 minutes), far below the 8 spm target. The Bitaxe's natural difficulty for 8 spm is only ~1024 -- it is 16x below DATUM's floor.

### No tiered payouts

TIDES scoring uses `share_weight = share_difficulty` uniformly; all shares valued equally per unit of difficulty. No pool in production uses difficulty-tiered multipliers.

## Relevance to ehash tranche design

1. Power-of-2 difficulty boundaries align with real hardware and real pool implementations.
2. The 16384 minimum floor means most Bitaxe shares in production are at diff=16384 (clamped at floor), not at their natural difficulty.
3. ehash tranche boundaries should align with these power-of-2 vardiff assignments.
4. The NiceHash 524288 floor shows that large hashrate sources get different minimum difficulty treatment.
