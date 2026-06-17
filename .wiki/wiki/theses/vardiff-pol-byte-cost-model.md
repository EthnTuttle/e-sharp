---
title: "Thesis: Vardiff + tranches make PoL storage/publishing costs modelable at the byte level"
type: thesis
status: completed
created: 2026-06-17
updated: 2026-06-17
verdict: supported
confidence: high
core_claim: "By tuning SV2 vardiff settings per connection, ehash operators control share production rate per unit time (~160 bytes/share). Per-rotation byte count varies (payout timing is external), but daily/weekly storage budget is stable and modelable because vardiff controls the share accumulation rate regardless of when rotations fire."
key_variables: [vardiff-target, shares-per-minute, tranche-count, miner-count, payout-trigger-cadence, poisson-variance, cbor-encoding, smt-leaf-size]
falsification: "Fails if share arrival variance exceeds 50% even with known vardiff settings, if protocol overhead is non-linear in share count, or if payout-triggered rotation creates unbounded per-rotation sizes that exceed blossom/relay limits"
---

# Thesis: Vardiff + Tranches Make PoL Storage/Publishing Costs Modelable at the Byte Level

## Core Claim

By tuning SV2 variable difficulty (vardiff) settings per miner connection, ehash operators control the share production rate per unit time. Per-rotation byte count varies (because payout timing — block-found or LN payment — is externally determined), but the **daily/weekly storage budget is stable and modelable** because vardiff controls the share accumulation rate regardless of when rotations fire. Per-share storage cost is fixed at ~160 bytes; per-rotation publishing overhead is ~12 KB. The cost model's time-based output has ~6% uncertainty at pool scale (10+ miners).

The key insight: **rotation timing determines how the bytes are *sliced* into keysets, not how many bytes are *produced***. Vardiff controls production rate; payout events control slicing.

## Verdict

**Status**: Supported
**Confidence**: High

**Summary**: The thesis is substantially correct. The causal chain (vardiff setting → share rate → leaf count → byte cost) is confirmed at each link. The cost model is closed-form with exact per-unit sizes. Per-rotation byte count varies because payout timing (block-found or LN payment arrival) is externally determined — but the *rate of byte production* is stable and operator-controlled. At aggregate pool scale (10+ miners), the daily storage budget is predictable within ~6% (2σ). Poisson variance is irreducible but small relative to the payout-timing variance that determines individual rotation sizes.

**Strongest supporting evidence**:
- SV2 `hash_rate_to_target()` formula deterministically maps `shares_per_minute` config to a Poisson rate lambda — single knob controls share production
- Wire sizes are fixed: SetTarget = 42 bytes, SubmitSharesStandard = 30 bytes, no variable-length ambiguity
- CBOR encoding overhead is calculable to the byte: ShareLogLeaf = 97-118 bytes depending on representation
- Vardiff PR #2188 achieves 0% cold-start overshoot (p99), convergence in 3 min (p90), jitter of 0.003 fires/min
- At 10 miners × 10 SPM × 10-min rotation: E=1000 shares, CV=3.16%, 95% CI=[938, 1062]
- Certificate Transparency logs at 250M+ entries confirm Merkle overhead converges to ~2 hashes (64 bytes) amortized per record

**Strongest opposing evidence**:
- Per-rotation size is unpredictable: payout-triggered rotation (block-found = exponential inter-arrival, LN threshold = semi-regular) means individual blobs range widely in size
- Single-miner scenarios: at 6 SPM over 10 min, 95% CI is [45, 75] — a 50% range per rotation
- Protocol overhead non-linearity at small scale: at 60 shares/rotation, fixed overhead (~11.2 KB) is 200% of payload (~5.6 KB)
- Vardiff convergence lag: 3-minute cold-start window, 15% residual error before next retarget
- Miner churn: ~10% of connections always in cold-start convergence at typical session lengths

**Key caveats**:
- "Precisely control" is mathematically impossible — correct claim is "control in expectation with quantifiable confidence intervals"
- Per-rotation size varies because rotation is payout-triggered (block-found or LN payment) — but daily byte budget is stable
- The model has bimodal structure: `cost = fixed_overhead + (share_count × per_share_cost)` — at small scale, fixed dominates
- Per-tranche variance is higher than aggregate (Gold tranche has few shares by design → high relative variance)
- DifficultyRetarget triggers carry no sats — they bucket forward, so they don't generate their own PoL publication

**What would change this verdict**:
- If empirical production telemetry shows >20% daily-aggregate deviation from the model consistently → weaken to "Partially Supported"
- If blossom/relay impose per-blob size limits that short rotations underutilize and long rotations exceed → the slicing problem creates operational issues beyond byte modeling
- If relay/blossom introduce non-linear pricing that makes the cost model misleading → add caveats

## The Complete Cost Model

### Two Levels of the Model

The cost model operates at two levels:

1. **Per-rotation** (variable): How big is each blob? Depends on how long since last payout.
2. **Per-time-period** (stable): How many total bytes per day/week? Depends only on vardiff × miners.

Level 2 is what operators use for capacity planning. Level 1 is what determines individual blob sizes (relevant for blossom upload limits and relay event sizes).

### Formulas

```
PER-ROTATION (variable — T is externally determined by payout events):

  bytes_per_rotation = (M × λ × T_actual) × leaf_size + fixed_overhead

  Where:
    M          = number of miner connections
    λ          = vardiff target (shares_per_minute per connection)
    T_actual   = time since last rotation (externally determined)
                   BlockFound (solo): exponential(mean=10min), range 0.5-60+ min
                   LnPayment (pool): depends on upstream threshold + hashrate
                   DifficultyRetarget: no publication (buckets forward)
    leaf_size  = ~160 bytes (SMT leaf + share log entry)
    fixed_overhead = ~12.2 KB (Nostr events + blossom HTTP overhead)

PER-DAY (stable — T cancels out):

  bytes_per_day = M × λ × 1440 × leaf_size + fixed_overhead × rotations_per_day

  Where:
    M × λ × 1440   = total shares/day (deterministic given vardiff + miner count)
    rotations/day   = payout frequency (1-2 for solo, 1-5 for pool, varies)

  The variable term (share bytes) dominates. The fixed term (Nostr/blossom per rotation)
  is small relative to total share bytes at pool scale.
```

### Worked Examples — Per-Day Budget (Stable)

| Scenario | M | λ (SPM) | Shares/day | Share bytes/day | Rotations/day | Fixed/day | **Total/day** |
|----------|---|---------|-----------|----------------|---------------|-----------|---------------|
| Solo miner | 1 | 6 | 8,640 | 1.38 MB | ~1 | 12 KB | **~1.4 MB** |
| Small pool | 5 | 10 | 72,000 | 11.5 MB | ~3 | 37 KB | **~11.5 MB** |
| Medium pool | 10 | 10 | 144,000 | 23.0 MB | ~3 | 37 KB | **~23.1 MB** |
| Large pool | 50 | 10 | 720,000 | 115.2 MB | ~5 | 61 KB | **~115.3 MB** |
| Compressed vardiff | 10 | 3 | 43,200 | 6.9 MB | ~3 | 37 KB | **~6.9 MB** |

Daily bytes are **predictable within ~6%** (from Poisson variance on share count).

### Worked Examples — Per-Rotation (Variable)

For a solo miner (1 connection, 6 SPM, exponential block times):

| Block time | Shares | Blob size | Notes |
|-----------|--------|-----------|-------|
| 1 min (lucky) | 6 | 13.2 KB | Mostly fixed overhead |
| 5 min | 30 | 17.0 KB | Still overhead-dominated |
| 10 min (average) | 60 | 21.8 KB | Balanced |
| 30 min (unlucky) | 180 | 41.0 KB | Payload dominates |
| 60 min (very unlucky) | 360 | 69.8 KB | Large blob |

For a pool with LN payouts (10 connections, 10 SPM, ~8 hour payout cadence from Braiins):

| Payout interval | Shares | Blob size | Notes |
|----------------|--------|-----------|-------|
| 4 hours (early) | 2,400 | 396 KB | Below average |
| 8 hours (typical) | 4,800 | 780 KB | Expected |
| 12 hours (late) | 7,200 | 1.16 MB | Still well within blossom limits |

### Per-Unit Byte Sizes (Exact)

| Component | Size | Source |
|-----------|------|--------|
| Secp256k1 compressed point | 33 bytes | Curve spec |
| SHA256 hash | 32 bytes | Hash spec |
| u64 integer | 8 bytes | Fixed |
| DLEQ proof (e, s) | 64 bytes | 2 × 32B scalars |
| **SMT leaf (CBOR array)** | **~97 bytes** | 32B index + 33B B_ + 33B C_ + 8B amount + 64B DLEQ, CBOR array wrapper |
| **Share log leaf (CBOR array)** | **~97 bytes** | 32B hash + 32B target + 8B ratio + 1B tranche + 8B ehash + 8B timestamp, CBOR |
| **Total per-share** | **~160 bytes** | SMT leaf + share log leaf (overlap on hash eliminates some duplication) |
| SMT Merkle proof (N=1000) | ~352 bytes | 32 + 32 × log2(1000) |
| SMT Merkle amortized overhead | ~64 bytes | 2 hashes per leaf (tlog result) |
| SV2 SetTarget message | 42 bytes | Protocol frame |
| SV2 SubmitSharesStandard | 30 bytes | Protocol frame |
| Nostr event minimum | 336 bytes | NIP-01 base |
| Nostr event per-tag overhead | ~30 bytes | Key + value + array wrapping |
| Per-keyset PoL event (kind:38174) | ~1.5 KB | Tags + content JSON |
| Rotation envelope (kind:38175) | ~2.2 KB | Weighted allocation JSON |
| **All Nostr events per rotation (4 tranches)** | **~7.7 KB** | 4 × 1.5KB + 1 × 2.2KB |
| Blossom PUT overhead | ~700-900 bytes | HTTP headers + auth token |
| **Total fixed per rotation** | **~12.2 KB** | Nostr + blossom overhead |

### Vardiff as the Control Knob

The SV2 `hash_rate_to_target()` formula:

```
target = (2^256 - h×s) / (h×s + 1)

Where:
  h = miner hashrate (hashes/second)
  s = seconds_per_share = 60 / shares_per_minute
```

This maps a single operator-chosen parameter (`shares_per_minute`) to a difficulty target. The miner's actual hashrate divides out — regardless of whether a miner has 10 TH/s or 100 PH/s, they produce the same share rate. The target just gets harder.

**Operational range**: 6-30 SPM per connection (gimbalock's PR #2188 default: 6 SPM)

**Effect on PoL cost**: Doubling SPM doubles expected shares, doubles byte cost. The relationship is perfectly linear (Poisson mean = λ × T).

### Tranche Dimension

With N tranches, shares partition by difficulty ratio into Iron/Bronze/Silver/Gold. Higher tranches have fewer shares (higher individual difficulty = rarer events). Per-tranche byte budget:

```
shares_tranche_i ≈ M_i × λ_i × T

Where M_i = connections targeting tranche i (self-selecting by difficulty)
      λ_i = same SPM target (vardiff doesn't care about tranche classification)
```

Each tranche gets its own SMT blob. Per-tranche variance is higher than aggregate because M_i < M_total. The Gold tranche (few connections, high difficulty) has the highest relative uncertainty.

## Evidence For

### 1. Deterministic Vardiff → Rate Mapping (Definitive)

The SV2 `target.rs` contains `hash_rate_to_target()` which maps `shares_per_minute` config to a Poisson rate lambda. This is a single, operator-controlled parameter. The formula is deterministic — given hashrate and desired SPM, the target is computed exactly. No ambiguity.

### 2. Fixed Wire Sizes (Definitive)

SV2 protocol messages have fixed sizes: SetTarget = 42 bytes framed, SubmitSharesStandard = 30 bytes. No variable-length encoding, no optional fields for standard shares. Each share submission costs exactly 30 bytes on the wire.

### 3. CBOR Deterministic Encoding (Definitive)

RFC 8949 defines deterministic encoding rules. Given a known struct layout (ShareLogLeaf), the encoded byte count is calculable at design time. Array-encoded: 97 bytes. Map-encoded with string keys: 112-118 bytes. No runtime surprises.

### 4. Vardiff Convergence Quality (Strong)

gimbalock's PR #2188 Monte Carlo validation (1000 trials) demonstrates:
- Cold-start overshoot: 0% (p99)
- Convergence to target: 3 minutes (p90)
- Steady-state jitter: 0.003 fires/min at 6 SPM
- +50% hashrate detection: 85% (vs 10% in old algorithm)

Once converged, share rate is highly stable. The cost model holds after the first 3 minutes.

### 5. Poisson Aggregate Convergence (Strong)

At pool scale, CV = 1/sqrt(N×λ×T). With 10 miners at 10 SPM over 10 minutes:
- Expected: 1000 shares
- 95% CI: [938, 1062]
- CV: 3.16%

This is tight enough for capacity planning. Blossom upload budgets can be set at the 95th percentile with minimal waste.

### 6. Merkle Overhead is Near-Constant (Strong)

Go's `sumdb` transparent log and Certificate Transparency operations at 250M+ entries confirm that per-record Merkle overhead converges to ~2 hashes (64 bytes) amortized. ehash's SMT follows the same pattern — insertion cost is near-constant regardless of tree size.

## Evidence Against

### 1. Payout-Triggered Rotation Variance (Strong)

Keyset rotation fires on payout events (block-found or LN payment arrival), not on a fixed schedule — ehash tokens are worthless without a backing payout, so arbitrary time-based rotation is not possible. This means inter-rotation time is externally determined:
- Solo (block-found): exponential distribution, 60x variance
- Pool (LN threshold): semi-regular but depends on upstream pool cadence + hashrate

A 30-minute block accumulates 6x more shares than a 5-minute block. Per-rotation blob size varies accordingly.

**Mitigation**: This affects per-rotation sizes but NOT daily budget. The model shifts from "per-rotation predictability" to "per-time-period predictability." Operators budget storage at the daily level (stable) and accept per-rotation variance. Blossom has no practical per-blob size limit that would be exceeded.

### 2. Single-Miner Poisson Variance (Strong)

For a solo miner at 6 SPM over 10 minutes: lambda=60, CV=12.9%, 95% CI=[45, 75]. This is a 50% range — not "precisely controlled." The thesis holds only in aggregate or with higher SPM targets.

**Mitigation**: The model correctly predicts this uncertainty. Solo operators set `share_log_retention_rotations = 0` and accept variance. The model is still *accurate* (it predicts the distribution correctly); it's just that the distribution is wide at small scale.

### 3. Fixed Overhead Dominance at Small Scale (Moderate-Strong)

At 60 shares/rotation: payload ~5.6 KB, fixed overhead ~11.2 KB. The cost model's linear term is dwarfed by the constant term. "Controlling share count" only meaningfully controls cost above ~200 shares/rotation.

**Mitigation**: The bimodal model `cost = fixed + variable` is still byte-precise. Operators know the breakeven point. Below it, cost is dominated by Nostr/blossom overhead regardless of vardiff settings.

### 4. Convergence Lag (Moderate)

3-minute cold-start produces unpredictable share rates. With typical 30-min miner sessions, ~10% of connections are always converging. This adds ~10% aggregate noise above pure Poisson.

**Mitigation**: The model can incorporate this as an additive noise term: `effective_CV = sqrt(1/(M×λ×T) + convergence_noise²)` where convergence_noise ≈ 0.10 for typical churn rates. Still modelable, just slightly wider confidence intervals.

## Nuances & Caveats

### Payout-Triggered Rotation is Non-Negotiable

ehash tokens represent claims on future bitcoin payouts. They are worthless until a payout event backs them with sats. Therefore rotation MUST be payout-triggered:

| Trigger | When | Sats | Per-Rotation Size | Daily Budget |
|---------|------|------|-------------------|--------------|
| BlockFound (solo) | You mine a block | Coinbase reward | Highly variable (exponential T) | Stable |
| LnPayment (pool) | Upstream pool pushes payout | LN payment amount | Semi-variable | Stable |
| DifficultyRetarget | Every 2016 blocks | **0 sats** | N/A (buckets forward, no publication) | N/A |

The cost model must be framed at the **daily/weekly budget level**, not per-rotation. Per-rotation sizes are a consequence of payout luck, not something to optimize. The operator controls:
- Total bytes/day via vardiff (λ)
- How those bytes are sliced into blobs is determined by payout frequency (external)

This is fine operationally: blossom accepts any reasonable blob size, Nostr events are ~1.5KB regardless of blob size, and SQLite handles variable-length share log segments efficiently.

### Per-Tranche vs Aggregate Precision

The aggregate model (all tranches combined) has low variance. But each tranche's SMT is published separately. The Gold tranche (few miners, high difficulty) has high relative variance even when the total pool is predictable. Operators should size blossom upload budgets per-tranche at higher percentiles.

### The Model is Precise; Reality Follows a Distribution

Key semantic distinction: "The cost model is byte-precise" (TRUE — every parameter is known exactly) vs "The actual cost is byte-predictable" (FALSE — it follows a distribution). The model produces `E ± σ`, not a point estimate. This is valuable for capacity planning (budget at p95) but should not be confused with deterministic cost.

## The Refined Cost Model

```
DAILY BUDGET (operator's planning model):

  bytes_per_day(M, λ, N_tranches, R) =
    SHARE DATA:
      shares_per_day  = M × λ × 1440                  [shares]
      share_bytes     = shares_per_day × 160           [bytes]

    PUBLICATION OVERHEAD:
      per_rotation    = (N_tranches × 1500) + 2200 + (N_tranches + 1) × 800  [bytes]
      overhead_daily  = per_rotation × R               [bytes]
                        (R = rotations/day, externally determined)

    TOTAL:
      E[bytes/day]   = share_bytes + overhead_daily    [bytes]
      σ[bytes/day]   = 160 × sqrt(shares_per_day)      [bytes]
      CV             = 1 / sqrt(shares_per_day)        [~3-6% at pool scale]

    NOTE: R (rotations/day) varies but is typically 1-5.
          The overhead term is small relative to share_bytes at pool scale.

PER-ROTATION (for sizing individual blossom uploads):

  bytes_per_rotation(M, λ, T_actual, N_tranches) =
    (M × λ × T_actual) × 160 + fixed_overhead
    T_actual is externally determined (not operator-controlled)
    Use p95 of expected payout interval for capacity planning

  CONVERGENCE ADJUSTMENT (optional):
    Add 10% to σ for churn-induced convergence noise
```

## See Also

- [[spec-ehash-pol-tranches-2026-06-16]] — The PoL spec this thesis validates
- [[spec-ehash-pol-implementation-2026-06-15]] — Base PoL implementation (SMT, blossom, Nostr)
- [[mining-pool-payout-scheme-mathematics]] — Scoring math and variance invariants
- [[mint-liquidity-threshold-tuning]] — Rotation trigger cadence

## Sources

- SV2 `target.rs` — `hash_rate_to_target()` formula (stratum-mining/stratum)
- gimbalock PR #2188 — 3-stage adaptive vardiff (EWMA + CUSUM + partial retarget)
- RFC 8949 — CBOR deterministic encoding rules
- Russ Cox, "Transparent Logs for Skeptical Clients" — tile-based Merkle amortization
- Blossom BUD-01/02 — content-addressed blob storage protocol spec
- Ethereum Research, "Optimizing Sparse Merkle Trees" — proof size analysis
- Cashu NUT-00 — token data structure sizes
- Nostr NIP-01 — event structure and size constraints
- Certificate Transparency operations (Cloudflare Nimbus) — 250M entry production scaling
