---
title: "Plan: Dynamic Tranche UI with Abstracted Multi-Mint Wallet"
type: plan
format: roadmap
sources:
  - wiki/concepts/tranche-configuration-ui-patterns.md
  - wiki/concepts/tranche-configuration-mobile-patterns.md
  - wiki/concepts/tranche-difficulty-band-calibration.md
  - wiki/concepts/share-tokenization-landscape.md
  - wiki/concepts/bark-melt-integration.md
  - wiki/concepts/cashu-nut-compliance-checklist.md
  - output/plan-tranche-config-endpoint-2026-06-13.md
  - output/plan-forge-full-wallet-2026-06-17.md
  - output/spec-mobile-wallet-ux-mvp-2026-07-08.md
  - output/adr-ehash-mobile-app-2026-06-06.md
generated: 2026-07-08
---

# Plan: Dynamic Tranche UI with Abstracted Multi-Mint Wallet

> Generated from [e# repo wiki](.wiki/_index.md) (10 articles consulted, 6 code crates reviewed)

## Executive Summary

Replace the hardcoded tier enum and single-mint assumption across both platforms (ehash-forge desktop and Android mobile) with a fully dynamic, data-driven tranche rendering system. The wallet abstracts its transport layer (HTTP for arbitrary Cashu mints, Iroh for daemon-paired mints) behind a unified trait, fetches tranche config at connect time, and renders N tranches with mint-provided labels and algorithmically assigned colors. The data model is scoped per-mint from day one so multi-mint support is additive later without a rewrite.

## Architecture Decisions

### Decision 1: Remove `Tier` enum — replace with index-based dynamic rendering

**Context**: `refiner-fire/src/types.rs` defines a 7-variant `Tier` enum (`Iron`..`Firstfruit`) used by both forge and the desktop wallet view. The mobile app hardcodes `["Iron", "Bronze", "Silver", "Gold"]`. Both break when connecting to a mint with different tranche count or naming.

**Options considered**:
- Option A: Expand the enum to cover all possible tiers (fragile, doesn't scale)
- Option B: Replace enum with `TrancheDescriptor { index, label, color }` populated from mint config at runtime
- Option C: Keep enum as a "known tier" hint but fall back to generic rendering

**Decision**: Option B — full replacement. `TrancheDescriptor` is the source of truth, populated from the mint's `GET /v1/tranches` response. Colors assigned by a deterministic palette function `fn tier_color(index: usize, total: usize) -> Color`.

**Consequences**: Breaking change to refiner-fire's public API. All consumers (forge, compact_view, forge_demo) must update. But the API surface is small and internal — no external crate consumers.

### Decision 2: Dual-transport `MintConnection` trait

**Context**: ADR-5 chose daemon-proxied Iroh for the mobile wallet. But "connect to any arbitrary mint" requires standard HTTPS (NUT API). The forge desktop already has an `IrohMintTransport`; it needs an HTTP equivalent.

**Options considered**:
- Option A: HTTP only for arbitrary mints (simplest but loses Iroh benefits for paired mints)
- Option B: Iroh only (limits to ehash ecosystem)
- Option C: Trait-abstracted — `MintConnection` trait with `HttpMintConnection` and `IrohMintConnection` implementations

**Decision**: Option C — `MintConnection` trait. Methods: `get_tranches()`, `get_keyset_lifecycle()`, `get_tokens()`, `melt()`, `info()`. Factory function inspects connection string to pick implementation.

**Consequences**: Both platforms share the same trait semantics (Rust trait in forge, Kotlin interface in mobile). HTTP implementation enables standard Cashu wallet interop. Iroh implementation preserves push notifications and daemon proxy benefits for paired mints.

### Decision 3: Per-mint scoping in data model (progressive multi-mint)

**Context**: User wants single-mint now but multi-mint capability later without rewrite.

**Options considered**:
- Option A: Global wallet state (current) — no mint scoping
- Option B: Per-mint namespacing in all data structures from day one

**Decision**: Option B — all state keyed by `mint_id: String` (derived from mint URL or Iroh NodeId). UI shows one mint at a time (selected), persistence stores N mints. Adding multi-mint UI later is purely a presentation change.

**Consequences**: Token store, tranche config cache, keyset lifecycle state all gain a `mint_id` key. Slightly more complex data structures now, but prevents a painful migration later. The mint selector UI is out of scope (future phase).

### Decision 4: Tranche config as mint capability (NUT-06 info + custom endpoint)

**Context**: Standard Cashu mints don't have `GET /v1/tranches`. How does the wallet know if a mint supports ehash tranches vs being a vanilla Cashu mint?

**Options considered**:
- Option A: Always call `/v1/tranches` and handle 404 gracefully (vanilla mint = 1 implicit tranche)
- Option B: Check NUT-06 info response for a custom `ehash` capability flag first
- Option C: Both — NUT-06 as fast probe, `/v1/tranches` as authoritative

**Decision**: Option A (pragmatic) — call `/v1/tranches`; if 404 or error, treat as a single-tranche vanilla Cashu mint with a generic "Default" label. No NUT-06 extension needed yet.

**Consequences**: Works with any Cashu mint today. Vanilla mints get a single-card UI showing total balance. ehash mints get the full dynamic tranche carousel. No protocol extension coordination needed.

---

## Implementation Phases

### Phase 1: Shared Types — Dynamic Tranche Descriptor (effort: 3hr)

**Goal**: Replace the static `Tier` enum with a data-driven `TrancheDescriptor` in the shared `refiner-fire` crate and `ehash-mobile-core` types.

**Tasks**:
- [ ] Remove `Tier` enum from `refiner-fire/src/types.rs`
- [ ] Add `TrancheDescriptor { index: usize, label: String, floor: f64, ceiling: f64, weight: u64, base_reward: u64, payout_multiplier: f64 }`
- [ ] Replace `TrancheInfo` with `TrancheDescriptor` in `KeysetState`
- [ ] Update `tier_color()` in `refiner-fire/src/colors.rs` to accept `(index, total)` instead of `Tier` — use HSL rotation for deterministic distinct colors: `hue = index * (360 / total) + offset`
- [ ] Update `display_name()` to use `descriptor.label` instead of `tier.label()`
- [ ] Update `refiner-fire/examples/forge_demo.rs` to construct descriptors from mock data
- [ ] In `ehash-mobile-core/src/types.rs`: add `TrancheConfig` struct (mirrors mint response), add `mint_id: String` to `TrancheBalance`
- [ ] In `ehash-mobile-protocol/src/lib.rs`: add `TrancheConfigInfo` to `Response` enum for tranche config delivery

**Dependencies**: None

**Validation**: `cargo build -p refiner-fire -p ehash-mobile-core -p ehash-mobile-protocol` compiles. Demo renders with dynamic labels.

**Wiki grounding**: Based on [tranche-difficulty-band-calibration](wiki/concepts/tranche-difficulty-band-calibration.md) which defines 5+ tiers with different names across configurations, and [tranche-configuration-ui-patterns](wiki/concepts/tranche-configuration-ui-patterns.md) which recommends 5-7 max for cognitive load but doesn't mandate a fixed set.

---

### Phase 2: MintConnection Trait — Transport Abstraction (effort: 4hr)

**Goal**: Define and implement the dual-transport abstraction for both platforms.

**Tasks — Rust (forge + shared)**:
- [ ] Create `crates/ehash-forge/src/mint_connection.rs` with trait:
  ```rust
  #[async_trait]
  pub trait MintConnection: Send + Sync {
      fn mint_id(&self) -> &str;
      async fn info(&self) -> Result<MintInfo>;
      async fn get_tranches(&self) -> Result<Option<TrancheConfigResponse>>;
      async fn get_keyset_lifecycle(&self) -> Result<Vec<KeysetLifecycleInfo>>;
      async fn get_tokens(&self) -> Result<TokenBalance>;
      async fn melt(&self, request: MeltRequest) -> Result<MeltResult>;
  }
  ```
- [ ] Implement `IrohMintConnection` (wraps existing `IrohMintTransport` from `mint_transport.rs`)
- [ ] Implement `HttpMintConnection` — standard reqwest client calling Cashu NUT endpoints + `/v1/tranches`
- [ ] Factory: `fn connect(url: &str) -> Box<dyn MintConnection>` — parse scheme (`ehash://` → Iroh, `https://` → HTTP)
- [ ] Handle `/v1/tranches` 404: return `None` (vanilla mint fallback)

**Tasks — Kotlin (mobile)**:
- [ ] Define `MintConnection` interface in `daemon/MintConnection.kt` with same method signatures (suspend fns)
- [ ] Implement `IrohMintConnection` wrapping `EhashRustBridge` (existing daemon proxy path)
- [ ] Implement `HttpMintConnection` using Ktor or OkHttp for direct mint HTTP calls
- [ ] Update `WalletViewModel` to accept a `MintConnection` instead of assuming daemon proxy
- [ ] Connection factory: inspect stored connection type to instantiate correct implementation

**Dependencies**: Phase 1 (types must exist)

**Validation**: Integration test — forge connects to a running ehash-mint via HTTP and retrieves tranche config. Mobile builds with both transport implementations.

**Wiki grounding**: Based on [adr-ehash-mobile-app ADR-5](output/adr-ehash-mobile-app-2026-06-06.md) which chose Iroh-proxy but acknowledged the trade-off of non-standard wallet. This phase resolves that gap.

---

### Phase 3: Tranche Config Discovery Flow (effort: 3hr)

**Goal**: On mint connection, fetch tranche config and build the dynamic rendering model.

**Tasks — Shared logic**:
- [ ] On successful `MintConnection` establishment:
  1. Call `get_tranches()`
  2. If `Some(config)` → build `Vec<TrancheDescriptor>` from response
  3. If `None` → synthesize single descriptor: `{ index: 0, label: "Default", floor: 0.0, ceiling: 1.0, weight: 1, ... }`
- [ ] Cache tranche config locally (per mint_id) — re-fetch on explicit refresh or reconnect
- [ ] Propagate config to UI layer as `MintProfile { mint_id, name, tranches: Vec<TrancheDescriptor>, global: GlobalConfig }`

**Tasks — Desktop (forge)**:
- [ ] Update `wallet_task.rs`: replace `convert_tranche_config()` with the new `MintProfile` construction
- [ ] Update `WalletState` to hold `MintProfile` instead of `Option<TrancheConfig>`
- [ ] `ForgeView::show()` reads descriptors from `MintProfile.tranches` for rendering

**Tasks — Mobile (Android)**:
- [ ] Add `MintProfile` data class to `DaemonTypes.kt`
- [ ] `WalletViewModel`: on connection, fetch tranche config and store as `MintProfile`
- [ ] Persist `MintProfile` to SharedPreferences/DataStore keyed by `mint_id` (offline display)
- [ ] `OfflineCache`: include tranche descriptors so wallet renders without connectivity

**Dependencies**: Phase 2 (transport trait)

**Validation**: Connect forge to mint → dynamic tier labels appear. Connect mobile to mint → carousel shows correct number of tranche cards with mint-provided names.

---

### Phase 4: Dynamic Desktop Forge UI (effort: 4hr)

**Goal**: Forge renders N tranches dynamically from `MintProfile` — no hardcoded tier assumptions.

**Tasks**:
- [ ] Update `forge_view.rs` keyset grouping: group by `descriptor.index` instead of `Tier` enum match
- [ ] Heading labels from `descriptor.label` (not hardcoded "The Furnace" per tier)
- [ ] Color per-keyset: `tier_color(descriptor.index, profile.tranches.len())`
- [ ] `compact_view.rs`: update the compact card rendering to use dynamic descriptors
- [ ] If more than 7 tranches: collapse lower-balance ones under an "Other" accordion (cognitive load guard per wiki)
- [ ] `render_header()`: show total balance, per-tranche subtotals in a horizontal bar proportional to balance distribution
- [ ] Tooltip on tranche header: show `floor..ceiling` ratio range, `base_reward`, `weight` (progressive disclosure Level 2)
- [ ] Melt dialog: populate tranche picker from dynamic list, show estimated sat value per tranche

**Dependencies**: Phase 3 (MintProfile available)

**Validation**: Run forge against an ehash-mint with 5 tranches → 5 distinct sections with correct labels/colors. Manually modify mint config to 3 tranches, refresh → UI updates to 3 sections.

**Wiki grounding**: [tranche-configuration-ui-patterns](wiki/concepts/tranche-configuration-ui-patterns.md): "Maximum tranches displayed: 5-7 simultaneously (Miller's Law)", "3-4 parameters visible per tranche", progressive disclosure for advanced options.

---

### Phase 5: Dynamic Mobile Tranche UI (effort: 5hr)

**Goal**: Mobile renders N tranche cards dynamically from mint config with appropriate colors and lifecycle state.

**Tasks**:
- [ ] Remove hardcoded `trancheNames = listOf("Iron", "Bronze", "Silver", "Gold")` from `WalletScreen.kt`
- [ ] Read tranche labels from `MintProfile.tranches[i].label`
- [ ] Dynamic color assignment: `trancheColor(index, total)` using Material 3 color harmonization (TonalPalette from seed hue)
- [ ] `TrancheCard`: accept `TrancheDescriptor` parameter instead of index lookup
- [ ] `KeysetStateBadge`: unchanged (state is universal: Active/Calculating/Melting/Expired)
- [ ] Card count = `balance.tranches.size` (dynamic, not fixed 4)
- [ ] HorizontalPager pageCount from data, not constant
- [ ] If mint has >7 tranches: paginated grid (2 columns) instead of single-row pager
- [ ] Empty state per tranche: "No tokens in {label} yet" with the tier's assigned color
- [ ] `MeltingDeadlineBanner`: render with dynamic tranche label from descriptor
- [ ] Add "Mint Info" expandable section at bottom showing mint name, fee, tranche count, melting expiry

**Dependencies**: Phase 3 (MintProfile available), Phase 1 (descriptor types in mobile-core)

**Validation**: Connect mobile to ehash-mint → carousel shows all tranches with mint-provided names. Test with 2-tranche config and 7-tranche config to verify dynamic rendering.

**Wiki grounding**: [tranche-configuration-mobile-patterns](wiki/concepts/tranche-configuration-mobile-patterns.md): card stacks, bottom-sheet editing, progressive disclosure on small screens. [spec-mobile-wallet-ux-mvp](output/spec-mobile-wallet-ux-mvp-2026-07-08.md): carousel of keyset buckets.

---

### Phase 6: Per-Mint Data Model & Persistence (effort: 3hr)

**Goal**: Scope all wallet state by `mint_id` so multi-mint is additive later.

**Tasks — Desktop (forge)**:
- [ ] `WalletState` becomes `HashMap<String, MintWalletState>` keyed by `mint_id`
- [ ] Current UI reads from `active_mint_id` selection (initially the only configured mint)
- [ ] Token store: namespace proofs by `mint_id` in wallet.json
- [ ] Config persistence: save `MintProfile` per mint to `~/.ehash/mints/{mint_id}/config.json`
- [ ] Connection manager: holds active `MintConnection` per configured mint

**Tasks — Mobile (Android)**:
- [ ] `WalletStore`: key all token data by `mint_id`
- [ ] `MintStore`: store `List<MintEntry>` instead of single `mintNodeId`
- [ ] `MintEntry { id, name, connectionType, endpoint, trancheConfig, addedAt }`
- [ ] `WalletViewModel.uiState.balance`: scoped to selected `activeMintId`
- [ ] DataStore migration: wrap existing single-mint data under a default mint_id key

**Dependencies**: Phases 3-5 (UI is already dynamic)

**Validation**: Forge connects to mint, stores profile, restarts → profile loaded from disk. Mobile stores mint entry, kill app, reopen → profile and cached balance displayed.

---

### Phase 7: Onboarding — Connect to Arbitrary Mint (effort: 4hr)

**Goal**: User can connect to any mint by URL or QR, not just daemon-paired.

**Tasks — Mobile**:
- [ ] Add "Connect to Mint" flow (already partially exists in `MintConnectPrompt`)
- [ ] QR scanner: parse both `ehash://connect?...` (Iroh/daemon) and `https://mint.example.com` (HTTP direct)
- [ ] Manual entry: accept `https://` URL for standard Cashu mints
- [ ] On connect: call `info()` → display mint name, description, supported NUTs
- [ ] Call `get_tranches()` → show preview of tranche structure before confirming
- [ ] Confirmation screen: "This mint has N tranches: {labels}. Connect?"
- [ ] On confirm: persist `MintEntry`, set as active, navigate to wallet view

**Tasks — Desktop (forge)**:
- [ ] Settings panel: "Add Mint" with URL input field
- [ ] Connect flow: fetch info + tranches → display confirmation
- [ ] Persist to mint config directory
- [ ] Mint selector dropdown (if >1 mint configured) — grayed out for now, future multi-mint phase

**Dependencies**: Phase 6 (per-mint persistence)

**Validation**: Enter `https://localhost:3338` (running mint) → connect → wallet shows dynamic tranches. Enter `https://testnut.cashu.space` (vanilla Cashu mint) → connect → single "Default" tranche card.

**Wiki grounding**: [spec-mobile-wallet-ux-mvp](output/spec-mobile-wallet-ux-mvp-2026-07-08.md): "Connect to Mint" as entry point, mint confirmation screen.

---

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Vanilla Cashu mints don't have `/v1/tranches` | Non-ehash mints | Graceful 404 handling → single "Default" tranche. Works like a standard Cashu wallet. |
| Too many tranches overwhelm mobile UI | Fully dynamic rendering | If >7: paginated 2-column grid instead of horizontal pager. Cognitive load guard. |
| Breaking change to refiner-fire `Tier` enum | Phase 1 | Internal crate, no external consumers. Clean break is better than compatibility shim. |
| HTTP transport exposes wallet to MITM | Direct HTTPS connections | Require TLS (reject plain HTTP). For Iroh, transport is already encrypted. |
| Per-mint data model adds complexity before multi-mint ships | Progressive approach | Complexity is in the data layer (keyed maps), not the UI. UI stays single-mint until an explicit multi-mint phase. |
| Color collisions with many tranches | Algorithmic HSL assignment | Use perceptually uniform color space (OKLab) with minimum delta-E between adjacent tiers. Cap at 12 distinct hues. |

## Open Questions

- Should the wallet verify mint identity cryptographically (e.g. mint pubkey pinning) to prevent MITM on reconnect?
- For vanilla Cashu mints, should the wallet attempt to discover denomination structure from NUT-01 keyset amounts as a proxy for "tranches"?
- When multi-mint UI ships later, should tranches from different mints be visually distinct (different color families per mint)?
- Should there be a "mint compatibility" indicator showing which ehash-specific features are available vs standard Cashu?

## Sources Consulted

- [tranche-configuration-ui-patterns](../wiki/concepts/tranche-configuration-ui-patterns.md) — Two-mode architecture, cognitive constraints (7±2 max), progressive disclosure
- [tranche-configuration-mobile-patterns](../wiki/concepts/tranche-configuration-mobile-patterns.md) — Card stacks, bottom-sheet editing, touch targets
- [tranche-difficulty-band-calibration](../wiki/concepts/tranche-difficulty-band-calibration.md) — 5-tranche design, weight lever, earning curves
- [share-tokenization-landscape](../wiki/concepts/share-tokenization-landscape.md) — ehash's unique position, keyset lifecycle model
- [bark-melt-integration](../wiki/concepts/bark-melt-integration.md) — Future melt rail showing payment method extensibility
- [cashu-nut-compliance-checklist](../wiki/concepts/cashu-nut-compliance-checklist.md) — NUT-01/02/06 keyset discovery
- [plan-tranche-config-endpoint](../output/plan-tranche-config-endpoint-2026-06-13.md) — Already-implemented `GET /v1/tranches` response format
- [plan-forge-full-wallet](../output/plan-forge-full-wallet-2026-06-17.md) — Forge wallet architecture, ehash-cli library reuse
- [spec-mobile-wallet-ux-mvp](../output/spec-mobile-wallet-ux-mvp-2026-07-08.md) — MVP UX spec: carousel, lifecycle, melt flow
- [adr-ehash-mobile-app](../output/adr-ehash-mobile-app-2026-06-06.md) — ADR-5 Iroh proxy decision, now extended with HTTP alternative
