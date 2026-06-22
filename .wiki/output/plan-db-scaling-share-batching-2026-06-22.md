---
title: "Plan: DB Scaling via Share Batching & Tranche Tuning"
type: plan
format: roadmap
sources:
  - wiki/concepts/tranche-difficulty-band-calibration.md
  - wiki/concepts/ecash-mint-dos-threat-model.md
  - wiki/concepts/bitcoin-lightning-mint-operations.md
  - wiki/concepts/stateful-data-backups-and-custody.md
  - wiki/concepts/machine-migration-via-iroh.md
  - wiki/concepts/mining-pool-payout-attacks-and-risks.md
  - wiki/concepts/share-tokenization-landscape.md
generated: 2026-06-22
---

# Plan: DB Scaling via Share Batching & Tranche Tuning

> Generated from [e# Repo Knowledge Base](.wiki/_index.md) wiki (7 articles consulted)

## Executive Summary

Reduce ehash-mint database write pressure by 20-50x through three complementary changes: (1) raise Iron tranche floor to diff 1,024 with sub-floor share aggregation for low-hashrate miners, (2) reduce Iron `base_reward` from 1,000,000 to 100,000 (10x fewer denomination outputs per share), and (3) introduce 30-second epoch-based share batching that aggregates all shares per-miner into a single quote per epoch. Together these eliminate the Iron tranche's dominance of DB writes (currently 75% of share volume) while preserving accessibility for hobbyist hardware.

## Architecture Decisions

### Decision 1: Share Aggregation Window = 30 Seconds

**Context**: The [calibration article](../wiki/concepts/tranche-difficulty-band-calibration.md) shows a Bitaxe at 500 GH/s produces ~409 shares/hr at diff 1,024 (~7/min). Currently each share creates 1 quote + 1 payment + N blind_signatures. At 30s epochs, ~3-4 shares per Bitaxe are collapsed into 1 quote.

**Options considered**:
- 100-200ms micro-batch: pure DB transaction batching, ~5 shares per commit. Minimal latency but only 3-5x improvement.
- 30-second epoch: aggregates per-miner, 1 quote per epoch. 20-30x reduction in quote rows. Changes issuance granularity.
- Per-block: maximum compression but fundamentally different UX (miner waits ~10min for a quote).

**Decision**: 30-second epochs. The quote still appears quickly (within 30s), DB writes drop dramatically, and the issuance model stays share-granular (amount is sum of individual share calculations, not a new formula).

**Consequences**: Miners see one aggregated quote every 30s instead of per-share. Duplicate detection moves from per-share hash to per-share-within-epoch. Quote expiry semantics are unchanged (epoch quote expires at `now + quote_expiry_secs`).

### Decision 2: Sub-Floor Accumulation with Luck Passthrough

**Context**: Raising Iron floor to 1,024 would exclude Nerdminers (2 GH/s, natural diff 256). The [share tokenization landscape](../wiki/concepts/share-tokenization-landscape.md) positions ehash as "accessible to anyone" — hard exclusion contradicts this. Simultaneously, ehash leans into luck as a first-class property: a low-hashrate miner whose hash happens to beat a higher-tier threshold should be issued into that tier immediately.

**Options considered**:
- Hard exclude: reject shares below diff 1,024. Simplest but alienates hobbyists.
- Sub-Iron "Dust" tier: accept at 1 ehash each. Still creates DB rows.
- Difficulty accumulation (uniform): buffer all sub-floor shares until threshold, issue Iron. Destroys upward luck signal.
- **Difficulty accumulation with luck passthrough**: buffer sub-floor shares into Iron accumulator, BUT if any share qualifies for a higher tier (Bronze+), issue immediately into that tier.

**Decision**: Accumulation with luck passthrough. Two paths per incoming share:

1. **Share qualifies for a tranche (difficulty_ratio ≥ Iron floor)**: Issue immediately into the appropriate tier. No batching, no delay. A Nerdminer that lucks into a Silver-level hash gets Silver tokens right then.
2. **Share is sub-floor (difficulty_ratio < Iron floor)**: Accumulate per-miner. When the summed difficulty crosses the floor threshold, issue one Iron-tier quote for the batch.

**Consequences**: Luck expresses upward — rare events get instant reward in the correct tier. The boring expected case (sub-floor) is purely a DB optimization. No miner is excluded. The Poisson process guarantees every hash has nonzero probability of hitting any tier, and that's fully preserved. Accumulator state is small (one `u64` per active sub-floor miner).

### Decision 3: Reduce Iron base_reward to 100,000

**Context**: Current Iron `base_reward` of 1,000,000 means a typical Iron share (e.g., diff 1,024, delta 1,024 from floor 0) mints 1,024,000,000 ehash units. Decomposed into power-of-2 Cashu denominations, that's ~30 blind_signature rows per share. At 100,000, the same share mints 102,400,000 — still ~27 rows, but the key improvement is that sub-floor aggregated shares (smaller amounts) produce fewer denominations.

**Decision**: Reduce to 100,000. Combined with the new floor at 1,024 (delta-from-floor starts at 0, not at diff-0), a share at diff 2,048 earns `(2,048 - 1,024) × 100,000 = 102,400,000` — a manageable denomination count. The supply compression ratio between Iron and Firstfruit stays at 62.5x (100,000 / 1,600).

**Consequences**: All existing Iron token holders have tokens at the old denomination scale. This is fine — old keysets remain redeemable at their original `base_reward`. New keysets after rotation use the new scale. No migration needed.

### Decision 4: Stay on SQLite with Batching

**Context**: [Bitcoin/Lightning/Mint Operations](../wiki/concepts/bitcoin-lightning-mint-operations.md) notes CDK recommends postgres for production. However, batch inserts in SQLite WAL mode can sustain ~50,000 inserts/sec in a single transaction.

**Decision**: Defer Postgres. 30-second epoch batching at 5M shares/day = ~170k quotes/day (~2/sec peak). Well within SQLite's batch capacity. Revisit when share volume exceeds ~50M/day.

**Consequences**: KeysetStore stays as direct `rusqlite`. No CDK database-trait refactoring needed yet. The batch commit pattern is backend-agnostic anyway.

## Implementation Phases

### Phase 1: Share Epoch Accumulator (effort: 1-2 days)

**Goal**: Replace per-share quote creation with 30-second epoch batching.

**Tasks**:
- [ ] Create `ShareEpochAccumulator` struct in `crates/ehash-mint/src/mint/`:
  - HashMap<pubkey_hex, EpochBuffer> where EpochBuffer holds: accumulated shares (Vec<ShareReportData>), total_amount (u64), epoch_start (Instant)
  - `push(report: ShareReportData, tranches: &[TrancheConfig], config: &MintConfig)` — calculates ehash amount, adds to buffer, records share hash for dedup
  - `drain_ready(now: Instant) -> Vec<(pubkey_hex, EpochFlush)>` — returns buffers older than 30s
  - EpochFlush contains: total_amount, share_hashes (for dedup set), block_found (any share in epoch found block)
- [ ] Spawn a tokio interval task (every 5s) that calls `drain_ready()` and batch-creates quotes
- [ ] Move duplicate detection into the accumulator (check share_hash against in-epoch + seen_shares set before accepting)
- [ ] Wire into the existing `QuoteManager::process_share` path — instead of creating a quote immediately, push into the accumulator
- [ ] On block_found: flush that miner's epoch immediately (don't wait for 30s timer) to trigger keyset rotation promptly

**Dependencies**: None — this is additive to existing code.

**Validation**:
- Unit test: push 10 shares for same pubkey, drain after 30s → 1 EpochFlush with correct total_amount
- Unit test: duplicate share in same epoch → rejected
- Unit test: block_found share → immediate flush
- Integration test: existing `test_duplicate_share_rejection` still passes

**Wiki grounding**: The [machine migration article](../wiki/concepts/machine-migration-via-iroh.md) confirms JDC already uses a 10,000-share buffer — the pattern of buffering shares before forwarding is validated in the architecture.

### Phase 2: Batch Quote Commit (effort: 1 day)

**Goal**: Convert epoch flushes into batched SQLite transactions.

**Tasks**:
- [ ] Add `batch_create_quotes(flushes: Vec<(String, EpochFlush)>)` method to `EhashCdkMint` that:
  - Opens ONE transaction
  - Creates all MintQuotes in a loop (INSERT mint_quote + INSERT mint_quote_payments)
  - Commits once
- [ ] The drain task in Phase 1 calls `batch_create_quotes` instead of individual `process_share` calls
- [ ] Add metrics: log batch size and commit duration per flush cycle
- [ ] Ensure the `seen_shares` dedup set is updated atomically with the batch commit (all-or-nothing: if commit fails, share hashes remain "unseen")

**Dependencies**: Phase 1 (accumulator provides the flush batches).

**Validation**:
- Benchmark: compare single-share commits vs batch-10 and batch-50 on SQLite WAL
- Integration test: 100 shares across 5 miners → exactly 5 quotes created after 30s

**Wiki grounding**: [Stateful Data Backups](../wiki/concepts/stateful-data-backups-and-custody.md) warns about WAL-mode durability — batch commits are actually safer than rapid individual commits because they reduce WAL checkpoint pressure.

### Phase 3: Iron Floor Raise + Sub-Floor Accumulation with Luck Passthrough (effort: 1 day)

**Goal**: Raise Iron floor to 1,024. Sub-floor shares accumulate for DB efficiency, but lucky shares that beat a higher tranche threshold issue immediately into the correct tier.

**Tasks**:
- [ ] Update `default_tranches()` in `config.rs`: raise Iron floor (relative bands stay — floor expressed as `difficulty_ratio` equivalent to diff 1,024 at current network difficulty, recomputed on retarget)
- [ ] Add share routing logic at the entry point of `process_share`:
  ```
  match classify_share(difficulty_ratio, tranches):
    AboveFloor(tranche_idx) => issue immediately into tranche (existing path, enters epoch accumulator for batch commit)
    SubFloor => push into SubFloorAccumulator
  ```
  Key: classification uses the share's ACTUAL difficulty_ratio, not the channel's assigned difficulty. A lucky hash with ratio above Iron floor bypasses accumulation entirely — even from a Nerdminer channel.
- [ ] Add `SubFloorAccumulator`:
  - HashMap<pubkey_hex, SubFloorBuffer> with `accumulated_ratio: f64` (sum of difficulty_ratios)
  - When accumulated_ratio crosses Iron floor: synthesize an Iron-tier quote for the accumulated amount, clear buffer
  - The synthesized quote enters the epoch accumulator for batch commit (Phase 1)
- [ ] Update `base_reward` for Iron tranche from 1,000,000 to 100,000 in `default_tranches()`
- [ ] Log both paths: "sub-floor share accumulated" vs "lucky share issued into {tranche}"

**Dependencies**: Phase 1 (epoch accumulator is the destination for both paths' quotes).

**Validation**:
- Unit test: 4 shares at sub-floor ratio → 1 accumulated Iron quote
- Unit test: sub-floor miner submits share with ratio in Silver range → immediate Silver quote (no accumulation)
- Unit test: mix of 3 sub-floor + 1 lucky → 1 accumulated Iron quote + 1 immediate higher-tier quote
- Config validation: `TrancheConfig::validate()` still passes with new defaults

**Wiki grounding**: The [tranche calibration article](../wiki/concepts/tranche-difficulty-band-calibration.md) Section 1 establishes share discovery as a Poisson process — every hash has nonzero probability of exceeding any target. Section 6.5 confirms SV2 prevents post-hoc difficulty claiming, but the ACTUAL hash result (not assigned channel difficulty) determines which tier it qualifies for. The luck passthrough preserves this: ehash rewards provable work at whatever tier the work actually proves.

### Phase 4: Dedup Set Optimization (effort: 0.5 days)

**Goal**: Bound the in-memory duplicate detection set.

**Tasks**:
- [ ] Replace `seen_shares: HashMap<String, u64>` with a time-bucketed structure:
  - Option A: `HashMap` with aggressive TTL (equal to epoch window + margin, not 2× quote_expiry)
  - Option B: Two rotating HashSets (current epoch + previous epoch) — O(1) lookups, bounded size
- [ ] Since epoch batching already deduplicates within an epoch (Phase 1), the global dedup set only needs to catch cross-epoch duplicates
- [ ] With 30s epochs, duplicates can only arrive in adjacent epochs. Set TTL to 2 × epoch_window (60s) instead of 2 × quote_expiry (172,800s)
- [ ] This reduces the dedup set from potentially millions of entries to at most `shares_per_60s` entries (~10,000 at 5M shares/day)

**Dependencies**: Phase 1 (in-epoch dedup handles the common case).

**Validation**:
- Unit test: share submitted in epoch N, re-submitted in epoch N+1 → rejected
- Unit test: share from epoch N-3 (>60s ago) re-submitted → accepted (fine: the quote for it already committed, CDK's blind_signature table catches actual double-mint attempts)

**Wiki grounding**: The [DoS threat model](../wiki/concepts/ecash-mint-dos-threat-model.md) identifies spent-token DB growth as a key vector. Bounding the dedup set prevents the dedup mechanism itself from becoming a memory exhaustion vector.

### Phase 5: Observability & Tuning (effort: 0.5 days)

**Goal**: Instrument the new batching layer for operational visibility.

**Tasks**:
- [ ] Add Prometheus metrics (or tracing events for later OTLP export):
  - `ehash_epoch_flush_count` — number of epoch flushes per cycle
  - `ehash_epoch_shares_per_flush` — histogram of shares aggregated per miner per epoch
  - `ehash_batch_commit_duration_ms` — SQLite batch commit latency
  - `ehash_subfloor_pending_miners` — gauge of miners with accumulated but unflushed sub-floor shares
  - `ehash_dedup_set_size` — current size of cross-epoch dedup set
- [ ] Add a `/v1/stats/epochs` HTTP endpoint (or extend existing stats) showing:
  - Current epoch buffer depth (total shares pending)
  - Average batch size
  - Sub-floor accumulator depth
- [ ] Tunable config knobs:
  - `epoch_duration_secs: u64` (default: 30)
  - `sub_floor_threshold: u64` (default: 1024, matches Iron floor)
  - `dedup_ttl_secs: u64` (default: 60)

**Dependencies**: Phases 1-4.

**Validation**: Smoke test with `cargo test` + manual regtest run observing metrics.

**Wiki grounding**: [Observability & Logging](../wiki/concepts/observability-and-logging.md) established the tracing + OTLP pattern. New metrics follow the same `tracing::info!` instrumentation approach.

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Sub-floor miner never accumulates enough (goes offline) | Design choice | Add TTL on sub-floor buffers (e.g., 1hr). On expiry, issue a dust quote for whatever accumulated, or drop. |
| Block found during epoch but commit delayed 30s | Keyset rotation timing | Flush immediately on block_found (Phase 1 task). |
| Miner expects per-share quote for UX | UX expectation | NUT-28 endpoint can still report individual shares (event stream) even though quotes are epochal. |
| Batch commit failure loses an entire epoch of shares | SQLite durability | On commit failure: log, retry once, then fall back to individual inserts. Share data is still in memory. |
| Base_reward reduction perceived as "nerfing" existing miners | Economic change | New base_reward applies only to new keysets post-rotation. Old tokens unchanged. |
| Cross-epoch duplicate if network delivers same share twice across 30s boundary | Dedup window | 60s TTL on global dedup set covers adjacent epochs. Beyond that, CDK blind_signature uniqueness constraint catches at redemption time. |

## Open Questions

- **Absolute vs relative tranche boundaries**: This plan assumes Iron floor as absolute diff 1,024. If the codebase hasn't migrated to absolute bands yet (per the calibration article's recommendation), Phase 3 needs the absolute-band refactor first. Check current `difficulty_ratio` code path.
- **NUT-28 miner notification**: Should miners be notified of individual share acceptance (real-time event) separately from quote creation (epochal)? This affects the GUI/mobile UX.
- **Sub-floor persistence**: Should sub-floor accumulators be persisted to SQLite (survive restarts) or is loss-on-restart acceptable? For Nerdminers accumulating ~4 shares over 9 minutes, losing progress on a daemon restart is minor.

## Scaling Impact Estimate

| Metric | Before | After | Improvement |
|--------|--------|-------|-------------|
| Quotes/day (5M shares, 1000 miners) | 5,000,000 | ~170,000 (1 per miner per 30s epoch) | **30x** |
| blind_signature rows/day | ~100M (avg 20 outputs/quote) | ~3.4M | **30x** |
| Iron share volume (% of total) | 75% | ~5% (sub-floor aggregated, fewer quotes) | **15x** reduction in Iron's DB dominance |
| seen_shares memory | ~400 MB at 5M entries | ~8 MB at 10K entries | **50x** |
| SQLite commits/sec (peak) | ~60/sec (burst) | ~2/sec (batch) | **30x** |

## Sources Consulted

- [Tranche Difficulty Band Calibration](../wiki/concepts/tranche-difficulty-band-calibration.md) — share rate formulas, 5-tranche design, hardware share rates, attack analysis
- [Ecash Mint DoS Threat Model](../wiki/concepts/ecash-mint-dos-threat-model.md) — spent-token DB growth vector, keyset rotation epochs
- [Bitcoin/Lightning/Mint Operations](../wiki/concepts/bitcoin-lightning-mint-operations.md) — postgres-over-sqlite production recommendation (deferred)
- [Stateful Data Backups & Custody](../wiki/concepts/stateful-data-backups-and-custody.md) — WAL-mode SQLite constraints
- [Machine Migration via Iroh](../wiki/concepts/machine-migration-via-iroh.md) — 10K share buffer pattern validation
- [Mining Pool Payout Attacks & Risks](../wiki/concepts/mining-pool-payout-attacks-and-risks.md) — boundary gaming, hopping incentives
- [Share Tokenization Landscape](../wiki/concepts/share-tokenization-landscape.md) — ehash accessibility positioning
