---
title: "Plan: Tranche Config Endpoint"
type: plan
format: roadmap
sources:
  - wiki/concepts/tranche-configuration-ui-patterns.md
  - wiki/concepts/share-tokenization-landscape.md
  - output/spec-sv2-apps-fork-rewrite-2026-06-04.md
  - wiki/concepts/mining-pool-payout-scheme-mathematics.md
generated: 2026-06-13
---

# Plan: Tranche Config Endpoint

> Generated from [e# repo wiki](.wiki/) (5 articles + 3 supporting consulted)

## Executive Summary

Add a read-only `GET /v1/tranches` endpoint to ehash-mint that exposes the current tranche configuration (difficulty bands, weights, base rewards) plus computed display values (effective multipliers, difficulty ranges). Extend the existing lifecycle endpoint with `tranche_index` so clients can join keyset state to tranche metadata. Wire the GUI's Forge view to use real data instead of hardcoded placeholders.

## Architecture Decisions

### Decision 1: Dual-format response (raw + computed)

**Context**: The mint stores tranches as `TrancheConfig { floor, ceiling, base_reward, weight }` (difficulty ratios as f64, 0.0–1.0). The GUI's `refiner_fire` crate expects `TrancheInfo { tier, difficulty_min, difficulty_max, payout_multiplier }` — a display-oriented model with integer difficulties and a relative multiplier.

**Options considered**:
- Option A: Serve raw only, GUI translates (simple server, complex client)
- Option B: Serve display-only (loses precision, couples server to UI model)
- Option C: Both in a nested response (raw + computed section)

**Decision**: Option C — return both raw config and a `display` section with derived fields. Clients that understand the domain use raw; GUIs use display. This avoids duplicating domain logic across clients.

**Consequences**: Slightly larger response payload (~200 bytes extra). Server computes derived values once; all clients benefit. Future mobile app gets display values for free.

### Decision 2: Separate endpoint + lifecycle augmentation

**Context**: Tranche config is mint-global (one array, rarely changes). Keyset lifecycle is per-keyset and changes constantly. The GUI needs both joined.

**Options considered**:
- Option A: New endpoint only — clients make 2 requests and join locally
- Option B: Extend lifecycle only — tranche config duplicated per keyset
- Option C: Both — new `/v1/tranches` for full config, add `tranche_index` to lifecycle

**Decision**: Option C — `GET /v1/tranches` is the canonical source of truth; lifecycle entries gain a `tranche_index: usize` field so clients can trivially join. No duplication in the lifecycle response.

**Consequences**: Clients need one extra request on startup (cached after — config rarely changes). Lifecycle response stays compact.

### Decision 3: Read-only first, admin write deferred

**Context**: Operator currently configures tranches via TOML (`[[tranches]]` sections). Hot-reload via config watcher already exists in the GUI.

**Decision**: Ship GET endpoint only. Admin write (POST/PUT with auth) is a future phase after the alpha GUI ships. Operators continue using TOML + restart or file-watcher-based hot-reload.

**Consequences**: No auth/admin middleware needed now. Simpler security surface. Config changes require mint restart (acceptable for alpha — tranche config changes are rare).

## Implementation Phases

### Phase 1: Define response types in ehash-mint (effort: 1hr)

**Goal**: Add response structs for the tranche config endpoint.

**Tasks**:
- [ ] Create `crates/ehash-mint/src/http/tranche_config.rs`
- [ ] Define `TrancheConfigResponse` with `tranches: Vec<TrancheEntry>` + `global: GlobalConfig`
- [ ] `TrancheEntry` contains `raw: { floor, ceiling, base_reward, weight }` + `display: { difficulty_min, difficulty_max, payout_multiplier, tier_label }`
- [ ] `GlobalConfig` contains `mint_fee_percent`, `melting_expiry_blocks`, `ln_liquidity_threshold_sats`, `min_melt_sats`, `num_tranches`
- [ ] Implement conversion: `payout_multiplier = weight_i / min(weights)`, difficulty as `floor * network_difficulty_estimate`

**Dependencies**: None

**Validation**: `cargo test` on ehash-mint, response struct serializes correctly

**Wiki grounding**: Based on [share-tokenization-landscape](wiki/concepts/share-tokenization-landscape.md) difficulty-tranche keyset model and [tranche-configuration-ui-patterns](wiki/concepts/tranche-configuration-ui-patterns.md) which requires 3-4 visible params per tranche.

### Phase 2: Implement GET /v1/tranches handler (effort: 1hr)

**Goal**: Wire the handler into the axum router.

**Tasks**:
- [ ] Implement `get_tranches` handler that reads from `KeysetLifecycleManager::tranches()` and `config()`
- [ ] Add `TrancheConfigState` (or reuse `KeysetLifecycleState` which already has the manager)
- [ ] Register route in `http/mod.rs` router: `.route("/v1/tranches", get(get_tranches))`
- [ ] Include `tranche_count` and current active keyset count in response metadata

**Dependencies**: Phase 1

**Validation**: `curl localhost:<port>/v1/tranches` returns valid JSON with all tranche entries

### Phase 3: Extend lifecycle response with tranche_index (effort: 30min)

**Goal**: Add `tranche_index` to `KeysetLifecycleInfo` so clients can join.

**Tasks**:
- [ ] Add `pub tranche_index: usize` to `KeysetLifecycleInfo` in `http/keyset_lifecycle.rs`
- [ ] Populate from `KeysetLifecycle::tranche_index` (already stored in state.rs:206)
- [ ] Update ehash-cli's `KeysetLifecycleInfo` struct in `melt.rs` to include `tranche_index`

**Dependencies**: None (can parallel with Phase 1-2)

**Validation**: `GET /v1/keysets/lifecycle` response includes `tranche_index` per keyset

### Phase 4: Update ehash-cli client (effort: 1hr)

**Goal**: Add `get_tranches()` method to `MintClient` and expose types.

**Tasks**:
- [ ] Add `TrancheConfigResponse` + subtypes to `ehash-cli/src/client.rs` (or new `tranche.rs` module)
- [ ] Implement `MintClient::get_tranches(&self) -> Result<TrancheConfigResponse>`
- [ ] Re-export from `ehash-cli/src/lib.rs` for GUI consumption
- [ ] Update `get_keysets_lifecycle` response parsing to include `tranche_index`

**Dependencies**: Phase 2, Phase 3

**Validation**: `ehash-cli` builds, new types accessible from GUI crate

### Phase 5: Wire GUI forge adapter to real data (effort: 2hr)

**Goal**: Replace hardcoded `TrancheInfo` in `ehash-gui/src/forge.rs` with data from the mint.

**Tasks**:
- [ ] Add tranche config fetch to `wallet_task` (one-shot on startup + refresh on config change)
- [ ] Store `Vec<TrancheConfigEntry>` in `WalletState` (or separate `TrancheState`)
- [ ] Update `ForgeState::build_snapshot()` to map real tranche data → `refiner_fire::TrancheInfo`
- [ ] Map `tranche_index` → tier (if N tranches defined, assign Iron..Firstfruit by position or let the endpoint's `tier_label` drive it)
- [ ] Replace hardcoded `difficulty_min/max`, `payout_multiplier`, `phase_age_secs`, `secs_until_expiry`, `max_lifetime_secs` with computed values from lifecycle + config
- [ ] Compute `phase_age_secs` from `KeysetLifecycle::created_at` vs now
- [ ] Compute `secs_until_expiry` from `entered_at_height` + `melting_expiry_blocks` (convert blocks → estimated seconds using 600s/block)
- [ ] Graceful fallback: if mint unreachable, keep current hardcoded defaults (don't crash)

**Dependencies**: Phase 4

**Validation**: Run `ehash-gui` against a running mint — Forge view shows real tranche names, difficulties, and multipliers. Keyset cards show accurate countdown timers.

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Network difficulty not available on mint | Mint doesn't query getmininginfo | Display section uses `floor * 2^48` as proxy difficulty (max target); document as "relative difficulty" not absolute |
| Tranche config changes mid-keyset | Hot-reload support | Endpoint serves current config; lifecycle entries retain their original tranche_index at creation time |
| GUI polls /v1/tranches too often | Rate limiting concerns per [ecash-mint-dos-threat-model](wiki/concepts/ecash-mint-dos-threat-model.md) | Fetch once on startup + on explicit refresh; cache in GUI state |
| refiner_fire Tier enum doesn't match N tranches | Fixed 5-variant enum | Map by position (0→Iron..4→Firstfruit); if >5 tranches, extend enum or fall back to generic labels |

## Open Questions

- Should the endpoint include historical tranche configs (for expired keysets that used a different config), or only current?
- When the admin write path ships (future phase), should it trigger keyset rotation immediately or wait for next natural trigger?
- Should `payout_multiplier` in the display section be relative to the lowest-weight tranche (current plan) or absolute?

## Sources Consulted

- [share-tokenization-landscape](wiki/concepts/share-tokenization-landscape.md) — difficulty-tranche keyset model, ehash's position in the 3-layer landscape
- [tranche-configuration-ui-patterns](wiki/concepts/tranche-configuration-ui-patterns.md) — 3-4 visible params per tranche, progressive disclosure
- [sv2-apps fork rewrite spec](output/spec-sv2-apps-fork-rewrite-2026-06-04.md) — wire protocol context, `TrancheConfig` struct origin
- [mining-pool-payout-scheme-mathematics](wiki/concepts/mining-pool-payout-scheme-mathematics.md) — scoring math underlying weight-based payout
- [ecash-mint-dos-threat-model](wiki/concepts/ecash-mint-dos-threat-model.md) — rate limiting for new endpoints
