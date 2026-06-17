---
title: "Thesis: Vardiff + tranches make PoL storage/publishing costs modelable at the byte level"
type: thesis
status: completed
created: 2026-06-17
updated: 2026-06-17
verdict: supported
confidence: high
core_claim: "By tuning SV2 vardiff settings per connection, ehash operators control expected share production rate, making PoL data volume per rotation modelable with ~6% uncertainty at pool scale, with per-share cost fixed at ~160 bytes"
key_variables: [vardiff-target, shares-per-minute, tranche-count, miner-count, rotation-cadence, poisson-variance, cbor-encoding, smt-leaf-size]
falsification: "Fails if share arrival variance exceeds 50% even with known vardiff settings, if protocol overhead is non-linear in share count, or if hidden scaling factors break the cost model"
---

# Thesis: Vardiff + Tranches Make PoL Storage/Publishing Costs Modelable at the Byte Level

## Core Claim

By tuning SV2 variable difficulty (vardiff) settings per miner connection, ehash operators can control the *expected* share production rate per miner. For time-based rotations at pool scale (10+ miners), total PoL data volume per rotation is modelable with ~6% uncertainty (2-sigma), with per-share storage cost fixed at ~160 bytes and per-rotation publishing overhead of ~12 KB. The cost model's parameters are exact to the byte; its outputs follow a Poisson distribution with variance equal to mean share count.

## Verdict

**Status**: Supported
**Confidence**: High

**Summary**: The thesis is substantially correct. The causal chain (vardiff setting → share rate → leaf count → byte cost) is confirmed at each link. The cost model is closed-form with exact per-unit sizes. However, the original formulation ("precisely control") is mathematically overstated — Poisson variance is irreducible, so actual cost follows a distribution, not a point estimate. At aggregate pool scale the uncertainty is small enough (3-6%) to be operationally "precise" for capacity planning.

**Strongest supporting evidence**:
- SV2 `hash_rate_to_target()` formula deterministically maps `shares_per_minute` config to a Poisson rate lambda — single knob controls share production
- Wire sizes are fixed: SetTarget = 42 bytes, SubmitSharesStandard = 30 bytes, no variable-length ambiguity
- CBOR encoding overhead is calculable to the byte: ShareLogLeaf = 97-118 bytes depending on representation
- Vardiff PR #2188 achieves 0% cold-start overshoot (p99), convergence in 3 min (p90), jitter of 0.003 fires/min
- At 10 miners × 10 SPM × 10-min rotation: E=1000 shares, CV=3.16%, 95% CI=[938, 1062]
- Certificate Transparency logs at 250M+ entries confirm Merkle overhead converges to ~2 hashes (64 bytes) amortized per record

**Strongest opposing evidence**:
- Block-triggered rotation introduces 60x inter-block time variance that overwhelms all other sources
- Single-miner scenarios: at 6 SPM over 10 min, 95% CI is [45, 75] — a 50% range
- Protocol overhead non-linearity at small scale: at 60 shares/rotation, fixed overhead (~11.2 KB) is 200% of payload (~5.6 KB)
- Vardiff convergence lag: 3-minute cold-start window, 15% residual error before next retarget
- Miner churn: ~10% of connections always in cold-start convergence at typical session lengths

**Key caveats**:
- "Precisely control" is mathematically impossible — correct claim is "control in expectation with quantifiable confidence intervals"
- Block-based rotation adds a variance source that vardiff cannot control; time-based rotation recommended for predictable costs
- The model has bimodal structure: `cost = fixed_overhead + (share_count × per_share_cost)` — at small scale, fixed dominates
- Per-tranche variance is higher than aggregate (Gold tranche has few shares by design → high relative variance)

**What would change this verdict**:
- If empirical production telemetry shows >20% deviation from the model consistently → weaken to "Partially Supported"
- If rotation is exclusively block-triggered and cannot be made time-based → weaken (block variance dominates)
- If relay/blossom introduce non-linear pricing that makes the cost model misleading → add caveats

## The Complete Cost Model

### Formula

```
bytes_per_rotation = (M × λ × T) × leaf_size + fixed_overhead

Where:
  M          = number of miner connections
  λ          = vardiff target (shares_per_minute per connection)
  T          = rotation duration (minutes)
  leaf_size  = ~160 bytes (SMT leaf + share log entry)
  fixed_overhead = ~12.2 KB (Nostr events + blossom HTTP overhead)

Variance:
  share_count ~ Poisson(M × λ × T)
  CV = 1 / sqrt(M × λ × T)
  95% CI = E ± 1.96 × sqrt(E) shares
  95% CI (bytes) = E×160 ± 1.96 × sqrt(E) × 160 + fixed_overhead
```

### Worked Examples

| Scenario | M | λ (SPM) | T (min) | E[shares] | CV | 95% CI (shares) | E[bytes] | 95% CI (bytes) |
|----------|---|---------|---------|-----------|-----|-----------------|----------|----------------|
| Solo miner | 1 | 6 | 10 | 60 | 12.9% | [45, 75] | 21.8 KB | 19.4-24.2 KB |
| Small pool | 5 | 10 | 10 | 500 | 4.5% | [456, 544] | 92.2 KB | 85.2-99.3 KB |
| Medium pool | 10 | 10 | 10 | 1000 | 3.2% | [938, 1062] | 172.2 KB | 162.3-182.1 KB |
| Large pool | 50 | 10 | 10 | 5000 | 1.4% | [4861, 5139] | 812.2 KB | 789.9-834.4 KB |
| Compressed vardiff | 10 | 3 | 10 | 300 | 5.8% | [266, 334] | 60.2 KB | 54.8-65.6 KB |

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

### 1. Block-Time Variance (Strong)

If keyset rotation is triggered by pool block discovery, inter-block times follow an exponential distribution with 60x variance (mean 10 min, range 0.5-30 min typical). A 30-minute block accumulates 6x more shares than a 30-second block. Vardiff cannot control this — it's an external random variable.

**Mitigation**: Use time-based rotation (fixed T) rather than block-triggered. Or: use the LN liquidity threshold trigger, which is more operator-controllable. The cost model is accurate for these rotation strategies.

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

### Block-Triggered vs Time-Triggered Rotation

The cost model's accuracy depends critically on rotation trigger choice:

| Trigger | Rotation Time Variance | Model Accuracy |
|---------|----------------------|----------------|
| Fixed-time (e.g., every 10 min) | 0% | Excellent (Poisson only) |
| LN liquidity threshold | Low-moderate | Good (threshold smooths) |
| Block found (solo) | 60x (exponential) | Poor (time variance dominates) |
| Block found (pool, avg 1 block/hour) | Moderate | Fair (long avg smooths somewhat) |

For ehash: solo mining uses block-triggered rotation (unavoidable — you mine your own block). Pool mining can use LN threshold or time-based. The spec should document that **block-triggered rotation degrades cost predictability** and operators should factor this into capacity planning.

### Per-Tranche vs Aggregate Precision

The aggregate model (all tranches combined) has low variance. But each tranche's SMT is published separately. The Gold tranche (few miners, high difficulty) has high relative variance even when the total pool is predictable. Operators should size blossom upload budgets per-tranche at higher percentiles.

### The Model is Precise; Reality Follows a Distribution

Key semantic distinction: "The cost model is byte-precise" (TRUE — every parameter is known exactly) vs "The actual cost is byte-predictable" (FALSE — it follows a distribution). The model produces `E ± σ`, not a point estimate. This is valuable for capacity planning (budget at p95) but should not be confused with deterministic cost.

## The Refined Cost Model

```
bytes_per_rotation(M, λ, T, N_tranches) =
  FIXED:
    nostr_events   = (N_tranches × 1500) + 2200     [bytes]
    blossom_puts   = (N_tranches + 1) × 800          [bytes]
    total_fixed    = nostr_events + blossom_puts     [bytes]

  VARIABLE (per tranche i):
    E[shares_i]    = M_i × λ × T                    [shares]
    σ[shares_i]    = sqrt(E[shares_i])               [shares]
    leaf_bytes_i   = E[shares_i] × 160               [bytes]

  TOTAL:
    E[cost]        = total_fixed + Σ(leaf_bytes_i)   [bytes]
    σ[cost]        = 160 × sqrt(Σ(E[shares_i]))      [bytes]
    p95[cost]      = E[cost] + 1.96 × σ[cost]        [bytes]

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
