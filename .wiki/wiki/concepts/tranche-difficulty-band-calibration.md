---
title: "Tranche Difficulty Band Calibration"
category: concept
sources:
  - 2026-06-17-rosenfeld-pooled-mining-reward-analysis.md
  - 2026-06-17-schrijvers-incentive-compatibility-mining-pools.md
  - 2026-06-17-ocean-datum-gateway-vardiff.md
  - 2026-06-17-sv2-target-hashrate-conversion-formulas.md
  - 2026-06-17-chang-share-withholding-attack-2020.md
created: 2026-06-17
updated: 2026-06-17
tags: [tranche, difficulty, calibration, share-probability, balanced-issuance, sv2]
confidence: high
volatility: warm
summary: "Mathematics and design rationale for calibrating ehash's 5-tranche difficulty bands: share probability formulas, absolute vs relative bands, balanced issuance constraints, attack surfaces, and concrete hardware-class share rates."
---

# Tranche Difficulty Band Calibration

This article covers the mathematical foundations and design decisions for calibrating ehash's tranche difficulty bands -- the mechanism that maps share difficulty into discrete ecash token keysets with different denominations and supply characteristics.

## 1. Share Probability Mathematics

### Per-hash probability

At pool difficulty D, each hash attempt has probability:

```
P(valid share) = 1 / (D * 2^32)
```

This uses "pdiff" (pool difficulty), where difficulty 1 corresponds to target `0x00000000FFFFFFFF...F` and requires on average `2^32` (~4.295 billion) hashes.

### Expected share rate

A miner with hashrate H (hashes/second) at difficulty D produces shares at rate:

```
shares_per_second = H / (D * 2^32)
shares_per_hour   = H * 3600 / (D * 2^32)
```

Equivalently, the expected time between shares:

```
time_between_shares = D * 2^32 / H  (seconds)
```

### Poisson/exponential model

Share discovery is a Poisson process (Rosenfeld 2011). The number of shares found in time T follows a Poisson distribution with parameter:

```
lambda = H * T / (D * 2^32)
```

Inter-share times are exponentially distributed with rate `H / (D * 2^32)`. The process is memoryless -- past shares provide no information about future share timing.

### SV2 precise formula

The SV2 reference implementation uses a more precise formulation (from negative hypergeometric distribution):

```
target = (2^256 - s*h) / (s*h + 1)
expected_hashes = (2^256 - target) / (target + 1)
```

For practical pool difficulties (far below 2^224), this simplifies to `D * 2^32` with negligible error.

## 2. SV2 Share Difficulty Semantics

### Protocol mechanics

In Stratum V2, the **pool** controls share difficulty, not the miner:

1. Miner opens a channel declaring `nominal_hash_rate` (f32, H/s) and `max_target` (U256)
2. Pool responds with initial `target` via `SetTarget` message (U256 `maximum_target`)
3. Pool can adjust target at any time via subsequent `SetTarget` messages
4. Shares with hashes above target are rejected; valid shares are acknowledged with `new_shares_sum` (linear difficulty sum)

### Difficulty vs target

Target and difficulty are inverse:
```
difficulty = 2^256 / (target + 1)   (approximate, for high difficulty)
difficulty = pdiff_1_target / target  (exact pdiff definition)
```

Lower target = higher difficulty = harder to find shares.

### Vardiff behavior

SV2 vardiff (classic.rs) targets a constant share submission rate per miner. With a target of 6 shares/minute (ehash default), the assigned difficulty converges to:

```
channel_difficulty = hashrate * 10 / 2^32
```

(where 10 = seconds per share for 6 spm). This means:
- Bitaxe at 500 GH/s gets diff ~1,165
- S19 at 140 TH/s gets diff ~326,000
- S21 at 200 TH/s gets diff ~466,000

### The difficulty_ratio in ehash

The JDC computes `difficulty_ratio = network_target / channel_target`, which equals `channel_difficulty / network_difficulty`. This is always a tiny fraction for normal shares (10^-11 to 10^-6 at current network difficulty ~125T).

## 3. Absolute vs Relative-to-Network Bands

### Current implementation (relative)

The current ehash-mint code defines tranche boundaries as fractions of network difficulty in [0.0, 1.0]:

```rust
pub struct TrancheConfig {
    pub floor: f64,    // e.g., 0.001
    pub ceiling: f64,  // e.g., 0.01
    pub base_reward: u64,
}
```

With `difficulty_ratio = share_diff / network_diff`.

### Problem with relative bands

At network difficulty 124.93T:
- Bitaxe share (diff 1,165) has ratio = 9.3 * 10^-12
- S21 share (diff 466,000) has ratio = 3.7 * 10^-9
- ALL practical shares map to ratios between 10^-12 and 10^-8
- The range [0.0001, 1.0] is unreachable (ratio 0.0001 requires diff 12.49 billion)
- Boundaries shift every ~2 weeks with difficulty adjustments

### Recommended: absolute log-scale bands

Advantages of absolute difficulty thresholds:
1. **Stable token denominations**: No shift with network retargets
2. **Aligned with hardware**: Power-of-2 boundaries match DATUM/SV2 vardiff assignments
3. **Intuitive**: "diff 16384" is concrete; "0.000000000131 of network" is not
4. **Market-friendly**: Secondary market can price tokens by stable difficulty tier

Disadvantages:
- As network hashrate grows, the absolute difficulty of "hard" shares stays fixed while relative contribution shrinks
- May need periodic recalibration (yearly scale, not bi-weekly)
- **Does not self-adjust with difficulty retargets** — all miners shift when network difficulty changes, requiring manual boundary updates

### Revised recommendation: ratio-based with log-scale boundaries anchored at 1.0

*Updated 2026-06-24 based on production experience (see raw/notes/2026-06-24-ll-tranche-calibration-diagnosis.md).*

The ratio-based system (`difficulty_ratio = share_diff / network_diff`) is the correct coordinate system because it **automatically adjusts with difficulty retargets**. The problem was not the ratio approach but the boundary calibration — original boundaries [0, 2.0) are unreachable for any real miner.

Correct design:
- **Top tier (Firstfruit)**: ratio >= 1.0 (block-found, the anchor point)
- **Sub-tiers**: log-scale bands below 1.0 spanning the actual ratio space (~1e-11 to 1.0)
- **Floor**: a non-zero minimum ratio to prevent CPU miner DoS (connection flooding with trivial shares)

Proposed boundaries:

| Tier | Floor | Ceiling | Hardware class |
|------|-------|---------|---------------|
| Iron | min_ratio | 1e-9 | Bitaxe, Nerdminers (<2 TH/s) |
| Bronze | 1e-9 | 1e-6 | Individual ASICs (2–500 TH/s) |
| Silver | 1e-6 | 1e-3 | Farms (500 TH/s – 50 PH/s) |
| Gold | 1e-3 | 1.0 | Large operations approaching block-level |
| Firstfruit | 1.0 | ∞ | Block found — full network difficulty or above |

Each band spans ~3 orders of magnitude, so a typical 5% difficulty adjustment won't shift miners across tiers. The `base_reward` per tranche must be calibrated so that `typical_delta_within_band * base_reward` produces meaningful integer token amounts.

### Implementation (keeps f64 ratio)

```rust
pub struct TrancheConfig {
    pub floor: f64,    // e.g., 1e-9
    pub ceiling: f64,  // e.g., 1e-6
    pub base_reward: u64,
    pub weight: u64,
}
```

Classification remains: `difficulty_ratio >= floor && difficulty_ratio < ceiling`.

### Legacy: absolute band alternative

Replace the [0.0, 1.0] ratio space with absolute difficulty thresholds:

```rust
pub struct TrancheConfig {
    pub floor: u64,    // e.g., 16384 (absolute share difficulty)
    pub ceiling: u64,  // e.g., 524288
    pub base_reward: u64,
}
```

Classification becomes: `share.difficulty >= floor && share.difficulty < ceiling` rather than comparing a ratio. Requires periodic recalibration as network difficulty grows.

### Normalized-delta formula (revised 2026-06-24)

*See raw/notes/2026-06-24-ll-tranche-calibration-design-refinement.md.*

The raw delta formula `amount = (ratio - floor) * base_reward` requires enormous base_reward values (1e10+) when bands span tiny ratio ranges (1e-10 to 1e-7). This bloats the DB with nominally huge token amounts. The fix is to normalize the delta within each band:

```
normalized = (ratio - floor) / (ceiling - floor)   // [0.0, 1.0)
amount = (normalized * base_reward).round().max(1)
```

Now `base_reward` directly means "maximum tokens per share in this band":

| Tier | Floor | Ceiling | base_reward | Meaning |
|------|-------|---------|-------------|---------|
| Iron | min_ratio | 1e-7 | 100 | Shares earn 1-100 ehash |
| Bronze | 1e-7 | 1e-4 | 50 | Shares earn 1-50 ehash |
| Silver | 1e-4 | 1e-1 | 25 | Shares earn 1-25 ehash |
| Gold | 1e-1 | 10.0 | 10 | Shares earn 1-10 ehash |

Supply compression: higher tiers earn fewer tokens per share, but each token is weighted higher at melt. All values are human-readable and DB-friendly.

### Two-layer DoS floor (revised 2026-06-24)

The Iron tranche floor must not be zero — a zero floor allows CPU miners or scripts to flood connections with trivial shares. But the floor must not be so high that it excludes legitimate small miners (BitAxe, Nerdminers). Solution: two independently configurable layers.

1. **SV2 layer** (`min_channel_difficulty`): Hard reject at connection time. Set very low (just blocks scripts). A Nerdminer at 2 GH/s should still be able to connect.
2. **Mint layer** (`iron_floor_ratio`): Shares below this don't earn tokens immediately. They accumulate in the `SubFloorAccumulator` until crossing the threshold, then flush as a proper issuance. This batches tiny shares into meaningful economic units without rejecting the miner.

The BitAxe Gamma's floor: at ~1.2 TH/s, vardiff assigns diff ~2,048, producing ratio ~1.6e-11 at 125T network diff. Setting `iron_floor_ratio = 1e-10` means each share is sub-floor, but at ~330 shares/hr with avg ratio ~1.5e-10 per share, the accumulator flushes roughly every 1-2 shares — still frequent enough to feel responsive.

## 4. Balanced Issuance Calibration

### The balance problem

"Balanced issuance" means each tranche contributes approximately equal total token value to the economy over time. This requires:

```
value_per_token_k * tokens_issued_per_hour_k = constant across all k
```

### Token issuance rate per tranche

With the normalized-delta formula `amount = ((ratio - floor) / (ceiling - floor)) * base_reward`:

```
tokens_per_hour_k = sum_over_miners_in_k(shares_per_hour_i * amount_per_share_i)
```

Where `shares_per_hour_i = H_i * 3600 / (D_i * 2^32)` and `amount_per_share_i = normalized_delta_i * base_reward_k`.

### Simplified balance condition

For a tranche with total enrolled hashrate H_total_k at midpoint difficulty D_mid_k:

```
tokens_per_hour_k ~ H_total_k * 3600 * (D_mid_k - floor_k) * base_reward_k / (D_mid_k * 2^32)
```

For balance across tranches:

```
base_reward_k ~ C / (H_total_k * (D_mid_k - floor_k) / D_mid_k)
```

Since `(D_mid - floor) / D_mid` approaches 1 for wide bands, the primary lever is:

```
base_reward_k ~ C / H_total_k
```

**Key insight**: Balance is primarily a function of hashrate distribution across the miner population, not a knob the pool tunes via difficulty boundaries alone. The `base_reward` per tranche must be set inversely proportional to expected enrolled hashrate.

### Supply compression

Higher tranches (higher difficulty) should have LOWER base_reward, producing fewer but "denser" tokens. Each high-tier token represents more provable work, creating a natural scarcity gradient:
- Iron tokens: abundant, low per-token value, high velocity
- Firstfruit tokens: scarce, high per-token value, store-of-value character

## 5. The 5-Tranche Design

### Recommended band boundaries

Based on production vardiff data (OCEAN DATUM floors, SV2 vardiff convergence points) and hardware classes:

| Tranche | Difficulty Range | Power-of-2 | Typical Hardware | base_reward (relative) |
|---------|-----------------|------------|------------------|----------------------|
| **Iron** | 256 - 16,383 | 2^8 - 2^14 | Bitaxe, USB miners, Nerdminers (<2 TH/s) | 1,000,000 |
| **Bronze** | 16,384 - 524,287 | 2^14 - 2^19 | Small ASICs: S9, Bitaxe Gamma farms (2-50 TH/s) | 200,000 |
| **Silver** | 524,288 - 16,777,215 | 2^19 - 2^24 | Full ASICs: S19/S21 single units (50-500 TH/s) | 40,000 |
| **Gold** | 16,777,216 - 536,870,911 | 2^24 - 2^29 | Small farms (500 TH/s - 50 PH/s) | 8,000 |
| **Firstfruit** | 536,870,912+ | 2^29+ | Large farms, NiceHash, pool-forwarding (50+ PH/s) | 1,600 |

### Boundary rationale

- **Iron floor (256)**: Below this, shares are too cheap to verify. Matches CKPool's 10,000 minimum scaled for vardiff pools. Nerdminers at 2 GH/s produce ~26 shares/hr at diff 256.
- **Iron/Bronze boundary (16,384)**: DATUM's production minimum floor. Bitaxe natural difficulty at 8 spm. Natural split point between hobbyist and semi-serious hardware.
- **Bronze/Silver boundary (524,288)**: NiceHash minimum floor. Natural vardiff assignment for 50-100 TH/s miners at 6 spm.
- **Silver/Gold boundary (16,777,216)**: Natural vardiff for ~2 PH/s combined hashrate per channel. Separates individual units from farm-scale operations.
- **Gold/Firstfruit boundary (536,870,912)**: Natural vardiff for ~50 PH/s. Only large industrial operations or aggregated hashrate reaches this tier.

### Share rates by hardware class

| Hardware | Hashrate | Vardiff Target | Shares/hr | Tranche |
|----------|----------|---------------|-----------|---------|
| Nerdminer | 2 GH/s | 256 (clamped) | 26 | Iron |
| Bitaxe BM1366 | 500 GH/s | 1,024 | 409 | Iron |
| Bitaxe Gamma | 1.2 TH/s | 2,048 | 491 | Iron |
| S9 | 14 TH/s | 32,768 | 358 | Bronze |
| S19 XP | 140 TH/s | 262,144 | 448 | Bronze |
| S21 | 200 TH/s | 466,000 | 360 | Bronze* |
| S21 (pool assigns 2^19) | 200 TH/s | 524,288 | 320 | Silver |
| S21 XP Hyd | 473 TH/s | 1,048,576 | 378 | Silver |
| Small farm (20x S21) | 4 PH/s | 8,388,608 | 400 | Silver |
| Medium farm (grouped) | 40 PH/s | 67,108,864 | 500 | Gold |
| Large farm (grouped) | 500 PH/s | 1,073,741,824 | 390 | Firstfruit |

*Note: Whether an S21 lands in Bronze or Silver depends on the pool's vardiff target rate (6 spm puts it at boundary). The pool's minimum difficulty floor and rounding policy (power-of-2) determines the exact assignment.

### Vardiff-tranche alignment

Since pools use vardiff to target constant share rate (~6-10 spm), and vardiff assigns difficulty proportional to hashrate, the tranche a miner lands in is determined almost entirely by their hashrate:

```
tranche(miner) ~ f(hashrate)
```

This creates clean hardware-class segmentation. A Bitaxe always produces Iron tokens; an S21 always produces Bronze/Silver tokens. This is a feature, not a bug -- it creates distinct market segments with different liquidity and scarcity profiles.

## 6. Attack Considerations

### 6.1 Band-boundary gaming

**Attack**: Miner requests difficulty just above a tier boundary to qualify all shares for the higher tier's multiplier.

**Mitigation**: The delta-from-floor formula `amount = (difficulty - floor) * base_reward` means shares at the floor earn ZERO tokens for that tranche. A share at diff 524,289 (just above Silver floor) earns only `1 * 40,000 = 40,000` token units, while a share at diff 16,777,215 (Silver ceiling) earns `16,252,927 * 40,000`. There is no discontinuous jump at boundaries -- the reward is continuous across the entire difficulty space.

**Residual risk**: The base_reward multiplier DOES change at boundaries. A share at diff 524,287 (top of Bronze) earns `(524,287 - 16,384) * 200,000 = 101.6B` token units in Bronze, while at diff 524,288 it earns `1 * 40,000 = 40,000` in Silver. This creates a strong incentive to stay BELOW boundaries, not above them. Resolution: consider overlapping scoring where shares near boundaries earn partial credit in both tranches.

### 6.2 Share Withholding (SWH)

**Attack**: Selectively withhold high-difficulty shares to distort tranche token supply (Chang 2020).

**Impact in banded system**: If withholding reduces supply in a high-value tranche, the attacker's remaining tokens in that tranche appreciate. However, since ehash tokens are redeemable at fixed sat rates (not market-priced within the pool), this only affects secondary market dynamics.

**Mitigation**: The pool observes expected vs actual share submission rates per channel. Statistical detection of SWH is possible when submission rate deviates significantly from the Poisson expectation for the assigned difficulty.

### 6.3 Tier hopping (analogous to pool hopping)

**Attack**: Miner opens multiple channels at different difficulties to maximize value per hash by targeting specific tranches.

**Assessment**: With linear delta-from-floor scoring, the expected value per hash is:

```
E[value_per_hash] = P(share) * amount = (1/(D*2^32)) * (D - floor) * base_reward
                  = (D - floor) * base_reward / (D * 2^32)
```

For this to be equal across tranches (no hopping incentive):

```
(D - floor_k) * base_reward_k / D = constant
```

When D >> floor (true for most of each band), this simplifies to `base_reward_k = constant`, meaning all bands should have equal base_reward for strict hop-proofness. The deliberately UNEQUAL base_rewards in ehash's design (supply compression) intentionally create different expected value per hash across tiers -- this is the design choice that enables scarcity tiers but does create a theoretical hopping incentive.

**Mitigation**: Vardiff pins each miner to a specific difficulty based on their actual hashrate. A miner cannot freely choose their tranche without changing their physical hardware or splitting/combining channels (which the pool can rate-limit and monitor).

### 6.4 Variance and fairness

**Problem**: High-difficulty tranches are extremely noisy for miners with borderline hashrate.

**Quantification**: Coefficient of variation = `1/sqrt(n_shares_per_period)`. A miner finding 10 shares/hour has CV = 31.6% per hour. A miner finding 1 share/hour has CV = 100% per hour. The variance-maturity invariant (Rosenfeld) means this cannot be reduced without increasing averaging time.

**Fairness concern**: Large miners naturally operate at higher difficulties and produce more consistent token streams. Small miners in the Iron tranche have high share counts (low variance) but low per-token value. This is arguably fair -- each hash has the same expected value regardless of who produces it (within a tranche). The key invariant is:

```
E[value_per_hash] = base_reward_k * (D_k - floor_k) / (D_k * 2^32)
```

Within a single tranche, this is approximately constant for all miners (since D_k is approximately equal for all miners in the same tranche due to vardiff).

### 6.5 Amplification attack (Rosenfeld Section 7.5)

**Attack**: Miner retroactively claims a share qualifies for a higher tranche after seeing the hash result.

**Mitigation**: SV2 protocol guarantees this cannot happen. The pool sets target via `SetTarget` BEFORE issuing work. The miner cannot choose their difficulty post-hoc. Tranche classification is server-side based on the pre-committed channel difficulty.

## 7. Concrete Calibration Numbers

### Current mainnet parameters (June 2026)

- Network difficulty: ~125T (1.25 * 10^14)
- Network hashrate: ~926 EH/s
- Block interval: 600s target
- Block reward: 3.125 BTC

### Share rate table (comprehensive)

Formula: `shares_per_hour = hashrate * 3600 / (difficulty * 2^32)`

| Difficulty | Bitaxe 500GH | S9 14TH | S21 200TH | Farm 4PH |
|------------|-------------|---------|-----------|----------|
| 256 | 1,637/hr | 45,837/hr | 654,836/hr | 13.1M/hr |
| 1,024 | 409/hr | 11,459/hr | 163,709/hr | 3.27M/hr |
| 4,096 | 102/hr | 2,865/hr | 40,927/hr | 818k/hr |
| 16,384 | 25.6/hr | 716/hr | 10,232/hr | 205k/hr |
| 65,536 | 6.4/hr | 179/hr | 2,558/hr | 51.2k/hr |
| 262,144 | 1.6/hr | 44.8/hr | 640/hr | 12.8k/hr |
| 1,048,576 | 0.4/hr | 11.2/hr | 160/hr | 3.2k/hr |
| 16,777,216 | 0.025/hr | 0.7/hr | 10/hr | 200/hr |
| 536,870,912 | -- | 0.022/hr | 0.31/hr | 6.2/hr |

### Token issuance rate per tranche (steady state estimate)

Assuming a pool with 1 EH/s total hashrate, distributed as:
- 10,000 Bitaxes (5 PH/s total, 0.5% of pool) -> Iron tranche
- 500 S9-class (7 PH/s total, 0.7%) -> Bronze tranche
- 2,000 S21-class (400 PH/s total, 40%) -> Silver tranche
- 50 medium farms (400 PH/s total, 40%) -> Gold tranche
- 5 large operations (188 PH/s total, 18.8%) -> Firstfruit tranche

| Tranche | Pool hashrate | Shares/hr (all miners) | Tokens/hr (base_reward units) |
|---------|--------------|----------------------|------------------------------|
| Iron | 5 PH/s | ~4.1M | ~4.1T |
| Bronze | 407 PH/s | ~750k | ~75T |
| Silver | 400 PH/s | ~640k | ~640T |
| Gold | 400 PH/s | ~50k | ~1.68T |
| Firstfruit | 188 PH/s | ~6.2k | ~5.3T |

These rates can be tuned via `base_reward` to achieve any desired issuance balance. The key design freedom is choosing whether to optimize for:
- **Equal token count** across tranches (requires base_reward inversely proportional to share count)
- **Equal sat-value** across tranches (requires base_reward * sat_rate balanced)
- **Supply compression** (deliberate scarcity in upper tranches for store-of-value properties)

## 8. Earning Curve Economics (added 2026-06-25)

### The weight lever

Under vardiff, `base_reward` controls token volume but `weight` alone determines the economic earning curve. The derivation:

1. Vardiff holds submission rate constant across all miners (~6-10 spm)
2. 10x hashrate shifts a miner up exactly one log-decade band
3. Same normalized position within band -> same token count per share
4. Therefore, for neutral PoW accounting: `weight_N = 10 * weight_{N-1}`

### The linear (neutral) model

Uniform `base_reward = 50` across all bands. Weight grows geometrically at 10x per decade:

| Tier | Band | Reward | Weight | Earning per decade |
|------|------|--------|--------|-------------------|
| Pebble | [1e-12, 1e-11) | 50 | 1 | baseline |
| Dust | [1e-11, 1e-10) | 50 | 10 | 10x |
| Iron | [1e-10, 1e-9) | 50 | 100 | 100x |
| Bronze | [1e-9, 1e-8) | 50 | 1,000 | 1,000x |
| Silver | [1e-8, 1e-7) | 50 | 10,000 | 10,000x |
| Gold | [1e-7, 1e-4) | 50 | 100,000 | 100,000x |
| Firstfruit | [1e-4, 1.0) | 50 | 100,000,000 | block territory |

This achieves ~0.8-1.0 efficiency (earning_ratio / hashrate_ratio) across Bitaxe through S21 Pro. Multi-decade upper bands (Gold, Firstfruit) intentionally compress at the top since they serve as catch-alls for rare lucky shares and block finds.

### Alternative earning curves

The weight growth rate per band IS the economic policy:

| Growth rate | Character | Effect of 10x hashrate |
|-------------|-----------|----------------------|
| 10x/band | Neutral (linear) | 10x economic value |
| 3x/band | Community (diminishing) | 3x economic value |
| 30x/band | Whale-favoring (compounding) | 30x economic value |

All variants use identical band structure and base_reward. Only the weight column changes. This means the community can debate and adjust economic policy without touching the issuance machinery.

### Empirical validation (2026-06-25)

Tested against 8,237 real Bitaxe Gamma shares (24.6 hours, median ratio 4e-11):
- Linear model: Bitaxe earns 126,054 tokens across 5 bands (vs 8,237 under old config)
- Shares distribute: 79.5% Dust, 17.2% Iron, 1.7% Bronze, 0.2% Silver, 1.4% Pebble
- UX improvement: visible variety replaces uniform "1 ehash per share"

*See: raw/notes/2026-06-25-ll-tranche-economics-vardiff-linearity.md*

## See Also

- [mining-pool-payout-scheme-mathematics](mining-pool-payout-scheme-mathematics.md) -- formal scoring math (TIDES, PPLNS, geometric)
- [mining-pool-payout-attacks-and-risks](mining-pool-payout-attacks-and-risks.md) -- BWH, pool hopping, tokenization attacks
- [share-tokenization-landscape](share-tokenization-landscape.md) -- three-layer tokenization model
- [tranche-configuration-ui-patterns](tranche-configuration-ui-patterns.md) -- UI for configuring these bands
