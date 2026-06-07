---
title: "Plan: ehash rustdoc specification"
type: plan
format: spec
sources:
  - specs/sv2-messages.md
  - specs/keyset-lifecycle.md
  - crates/ehash-core/src/lib.rs
  - crates/ehash-sv2/src/lib.rs
  - crates/ehash-mint/src/lib.rs
  - crates/ehash-cli/src/lib.rs
  - crates/ehash-mint/src/keyset/state.rs
  - crates/ehash-mint/src/mint/melt.rs
  - crates/ehash-mint/src/config.rs
  - ~/.wiki/topics/ehash/wiki/concepts/ehash.md
  - ~/.wiki/topics/ehash/wiki/topics/hashpool.md
generated: 2026-06-02
---

# Plan: ehash Rustdoc Specification

> Generated from [e# repo wiki](.wiki/) and [ehash hub wiki](~/.wiki/topics/ehash/) (12 articles + 7 crate sources consulted)

## Executive Summary

Transform the existing ehash codebase documentation (inline `//!` doc-comments, markdown specs in `specs/`, and code comments) into a comprehensive, hostable Rustdoc specification. The spec will live as a dedicated `ehash-spec` crate (documentation-only, no code) that uses `#![doc = include_str!(...)]` to compose the specification from well-structured markdown files, rendered via `cargo doc` and publishable to GitHub Pages.

## Architecture Decisions

### Decision 1: Documentation-only crate vs. enriching existing crate docs

**Context**: The existing crates (`ehash-core`, `ehash-sv2`, `ehash-mint`, `ehash-cli`) already have solid inline rustdoc. The question is whether to create a new spec crate or expand inline docs.

**Options considered**:
- A) New `ehash-spec` crate — a `#![no_std]` lib with zero deps whose sole purpose is `#![doc = include_str!("../docs/...")]` at the crate root + modules, linking to the other crates via `[`ehash_sv2::ShareReport`]`
- B) Expand the existing `ehash-core` crate's top-level docs to include the full spec inline
- C) Use `mdbook` (separate tool, not rustdoc)

**Decision**: Option A — dedicated `ehash-spec` crate.
- Keeps implementation crates focused on API docs
- Allows cross-linking (`#[doc(inline)]` re-exports aren't needed; inter-crate links work)
- `cargo doc --open -p ehash-spec` gives a single entry point
- Publishable to docs.rs or GitHub Pages with zero extra tooling
- Can include mermaid/ASCII diagrams in the rendered HTML

**Consequences**: One new crate in the workspace; CI must build docs for it.

### Decision 2: Spec content organization

**Context**: The spec needs to cover: system overview, wire protocol, keyset lifecycle state machine, token economics, HTTP API, CLI interface, and deployment topology.

**Decision**: Organize as module-level docs mirroring logical architecture:
```
ehash-spec/
├── Cargo.toml
├── src/
│   └── lib.rs              # Crate-level: overview, goals, architecture diagram
└── docs/
    ├── overview.md         # System architecture, goals, trust model
    ├── identity.md         # EhashPubkey, hpub bech32 encoding
    ├── sv2-protocol.md     # Wire protocol: messages, framing, connection flow
    ├── keyset-lifecycle.md # State machine: states, transitions, triggers
    ├── token-economics.md  # Amount calculation, ratios, fees
    ├── melt-flow.md        # Melting: LN payout, quote validation, CDK integration
    ├── http-api.md         # REST endpoints: NUT-28, keyset lifecycle, BOLT12
    ├── cli.md              # ehash CLI wallet commands
    ├── configuration.md    # TOML config schema with all fields documented
    └── deployment.md       # Solo vs pool mode, topology diagrams
```

### Decision 3: Include inter-crate links to implementation

**Decision**: Use rustdoc inter-crate links (`[`ehash_sv2::ShareReport`]`) so readers can click through from spec prose to actual type/function definitions. This requires `ehash-spec` to depend on the other workspace crates (as dev-dependencies or regular deps with `doc` feature flag).

## Technical Specification

### System Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                        ehash system                           │
│                                                              │
│  ┌──────────┐   SV1    ┌────────────┐   SV2   ┌─────────┐  │
│  │  Miners  │ ────────>│ Translator │ ──────> │  JDC    │  │
│  │ (ASICs)  │          │ (SV1→SV2)  │         │         │  │
│  └──────────┘          └────────────┘         └────┬────┘  │
│                                                     │        │
│                     ┌───────────────────────────────┘        │
│                     │ Sv2 Noise (ext 0x0100)                 │
│                     ▼                                         │
│              ┌─────────────┐       ┌───────────────┐         │
│              │  ehash-mint │──────>│ CDK Mint      │         │
│              │  (daemon)   │       │ (Cashu NUTs)  │         │
│              └──────┬──────┘       └───────────────┘         │
│                     │                      │                  │
│              ┌──────┴──────┐        ┌──────┴──────┐          │
│              │ LDK Node    │        │ HTTP API    │          │
│              │ (Lightning) │        │ (axum)      │          │
│              └─────────────┘        └─────────────┘          │
│                                            ▲                  │
│                                            │                  │
│              ┌─────────────┐               │                  │
│              │  ehash-cli  │───────────────┘                  │
│              │  (wallet)   │                                  │
│              └─────────────┘                                  │
└─────────────────────────────────────────────────────────────┘
```

### Crate Structure (documentation modules)

```rust
// ehash-spec/src/lib.rs
#![doc = include_str!("../docs/overview.md")]

pub mod identity {
    #![doc = include_str!("../docs/identity.md")]
}
pub mod sv2_protocol {
    #![doc = include_str!("../docs/sv2-protocol.md")]
}
pub mod keyset_lifecycle {
    #![doc = include_str!("../docs/keyset-lifecycle.md")]
}
pub mod token_economics {
    #![doc = include_str!("../docs/token-economics.md")]
}
pub mod melt_flow {
    #![doc = include_str!("../docs/melt-flow.md")]
}
pub mod http_api {
    #![doc = include_str!("../docs/http-api.md")]
}
pub mod cli {
    #![doc = include_str!("../docs/cli.md")]
}
pub mod configuration {
    #![doc = include_str!("../docs/configuration.md")]
}
pub mod deployment {
    #![doc = include_str!("../docs/deployment.md")]
}
```

### Content Specification Per Module

#### `overview.md`
- System goals (privacy, no minimums, accountless mining)
- Trust model (mint custodial, ecash blind signatures)
- Component overview with links to each module
- Dependency map (SV2, CDK, LDK)

#### `identity.md`
- `EhashPubkey` type: 33-byte compressed secp256k1
- `hpub` bech32 encoding scheme (HRP = "hpub")
- Username parsing from SV2 `user_identity` field
- TLV encoding in extension messages

#### `sv2-protocol.md`
- Extension type `0x0100`
- Connection sequence diagram
- Message catalog: ShareReport (0x00), BlockFoundReport (0x01), RegisterChannelPubkey (0x02), ChainTipUpdate (0x03), MintConnectionSetup (0x04)
- Wire format tables for each message
- Noise NX handshake integration
- Design rationale (pre-computed ratio, no timestamps, fire-and-forget)

#### `keyset-lifecycle.md`
- State machine diagram (ASCII art)
- States: Active, Calculating, Orphaned, Melting, Expired
- Transitions with preconditions
- Payout triggers: BlockFound (100 confirmations), LnPayment (instant)
- Orphan bucketing and chained orphans
- Configuration parameters with defaults

#### `token-economics.md`
- Amount formula: `amount = difficulty_ratio * base_reward * multiplier`
- Minimum 1 ehash per valid share
- Ratio calculation when entering Melting: `ehash_to_sat_ratio = (available_sats - fee) / total_ehash`
- Mint fee deduction
- Default parameters (base_reward=1M, block_bonus=100x, fee=2%)

#### `melt-flow.md`
- Quote validation pipeline
- CDK `MintPayment` trait implementation
- LN invoice payment flow (pay-then-record atomic guarantee)
- Internal swap (no-invoice) path
- Minimum melt enforcement
- Expiry enforcement

#### `http-api.md`
- Standard Cashu NUT endpoints (via `cdk-axum`)
- Custom ehash payment method (`/v1/mint/quote/ehash`)
- NUT-28 pubkey lookup (`/v1/mint/quote/ehash/pubkey`)
- Keyset lifecycle endpoints (`/v1/keysets/lifecycle`, `/v1/keysets/lifecycle/{id}`)
- Melt preview (`/v1/keysets/melt/preview`)
- BOLT12 offer (`/v1/info/bolt12-offer`)

#### `cli.md`
- Wallet management (keypair, Schnorr signing)
- Quote discovery and minting
- Balance and proof management
- Send/receive (Cashu V4 tokens)
- Melt commands (list, preview, pay)

#### `configuration.md`
- Full TOML schema with field descriptions, types, defaults
- Sections: `[sv2]`, `[mint]`, `[database]`, `[bitcoin_rpc]`, `[ldk]`, `[keyset]`, `[logging]`
- Environment variable overrides (`EHASH_MINT__*`)
- Seed derivation (explicit `mint_seed` vs. domain-separated derivation from authority key)

#### `deployment.md`
- Solo mining mode vs. Pool mining mode
- Topology diagrams for each
- Mode switching behavior (automatic fallback)
- Template Provider requirements (solo)
- Vanilla pool compatibility (pool mode)

### Hosting Strategy

1. **GitHub Pages via CI**: Add a GitHub Actions workflow:
   ```yaml
   - cargo doc --no-deps -p ehash-spec
   - deploy to gh-pages branch
   ```

2. **Custom domain**: Optional CNAME for `spec.pioneerhash.dev` or similar

3. **docs.rs**: Since the crate is workspace-only and uses path deps, docs.rs won't build it automatically. GitHub Pages is the primary target.

### Data Model

No new runtime types. The `ehash-spec` crate is `#[doc(hidden)]` for code and contains only documentation modules. Optionally re-export key types from other crates for intra-doc linking:

```rust
#[doc(hidden)]
pub use ehash_core::EhashPubkey;
#[doc(hidden)]
pub use ehash_sv2::{ShareReport, BlockFoundReport, ChainTipUpdate, MintConnectionSetup, RegisterChannelPubkey};
#[doc(hidden)]
pub use ehash_mint::{KeysetState, KeysetLifecycle, PayoutTrigger, KeysetLifecycleConfig, Settings};
```

### Testing Strategy

- **Doc tests**: Ensure all code examples in spec markdown compile (even if `ignore`-annotated for runtime deps)
- **Link checking**: `cargo doc --document-private-items` with `-Dwarnings` to catch broken inter-crate links
- **CI gate**: Docs must build cleanly on each PR

## Implementation Phases

### Phase 1: Scaffold the crate (est. 30 min)
**Goal**: Create `crates/ehash-spec/` with Cargo.toml, empty lib.rs, and docs/ directory.
**Tasks**:
- [ ] Create `crates/ehash-spec/Cargo.toml` (workspace member, deps on other ehash crates)
- [ ] Create `crates/ehash-spec/src/lib.rs` with module stubs
- [ ] Create `crates/ehash-spec/docs/` directory with empty .md files
- [ ] Add to workspace members in root `Cargo.toml`
- [ ] Verify `cargo doc -p ehash-spec` builds
**Validation**: `cargo doc -p ehash-spec --open` shows the crate with module navigation

### Phase 2: Write core spec content (est. 2-3 hours)
**Goal**: Fill in the 9 markdown files with spec prose, diagrams, and wire format tables.
**Tasks**:
- [ ] Write `overview.md` — architecture, goals, trust model
- [ ] Write `identity.md` — EhashPubkey, hpub, TLV
- [ ] Write `sv2-protocol.md` — full wire protocol spec (migrate from `specs/sv2-messages.md`)
- [ ] Write `keyset-lifecycle.md` — state machine (migrate from `specs/keyset-lifecycle.md`)
- [ ] Write `token-economics.md` — formulas, parameters
- [ ] Write `melt-flow.md` — CDK integration, LN payment flow
- [ ] Write `http-api.md` — endpoint catalog with request/response examples
- [ ] Write `cli.md` — command reference
- [ ] Write `configuration.md` — full TOML schema
- [ ] Write `deployment.md` — topology, mode switching
**Validation**: Each doc builds without warnings, inter-crate links resolve

### Phase 3: Inter-crate linking and re-exports (est. 30 min)
**Goal**: Wire up rustdoc cross-references so spec prose links to actual types.
**Tasks**:
- [ ] Add `#[doc(hidden)]` re-exports of key types
- [ ] Convert prose references to `[`ehash_sv2::ShareReport`]` style links
- [ ] Test with `cargo doc --document-private-items` to ensure all links resolve
**Validation**: Clicking type names in rendered docs navigates to implementation

### Phase 4: CI and hosting (est. 30 min)
**Goal**: Automated doc builds and GitHub Pages deployment.
**Tasks**:
- [ ] Add `.github/workflows/docs.yml` for doc build + deploy
- [ ] Configure GitHub Pages branch/folder
- [ ] Add link-check step (`cargo doc -Dwarnings`)
- [ ] Optional: CNAME configuration
**Validation**: Push triggers doc deploy; spec is accessible at URL

### Phase 5: Deprecate standalone specs (est. 15 min)
**Goal**: Point `specs/` directory at the new authoritative location.
**Tasks**:
- [ ] Add note at top of `specs/sv2-messages.md` pointing to rustdoc
- [ ] Add note at top of `specs/keyset-lifecycle.md` pointing to rustdoc
- [ ] Update CLAUDE.md specs section to reference `ehash-spec` crate
**Validation**: No conflicting/divergent documentation

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Inter-crate links break on dependency updates | rustdoc linking is fragile across workspaces with patch deps | CI gate with `-Dwarnings`; fix forward |
| Spec drifts from implementation | All documentation projects | Keep spec in same repo; PR review must include spec updates for protocol changes |
| docs.rs can't build (path deps) | Workspace structure | GitHub Pages as primary; docs.rs is not a target |
| Large initial content writing effort | 9 docs × ~500 lines each | Phase 2 can be parallelized; existing specs/rustdoc cover ~60% of content already |

## Open Questions

1. **Custom CSS**: Should we add custom rustdoc CSS for better diagram rendering (e.g., wider tables)?
2. **Versioning**: Should the spec crate track semver independently or stay at workspace version?
3. **Audience split**: One spec for both integrators (wire protocol) and operators (deployment/config)? Or separate?

## Sources Consulted

- [sv2-messages.md](../../specs/sv2-messages.md) — full wire protocol (migrated to spec)
- [keyset-lifecycle.md](../../specs/keyset-lifecycle.md) — state machine (migrated to spec)
- [ehash wiki concept](~/.wiki/topics/ehash/wiki/concepts/ehash.md) — motivation and design goals
- [hashpool wiki topic](~/.wiki/topics/ehash/wiki/topics/hashpool.md) — accountless pool concept
- Crate lib.rs files — existing inline documentation
- [ehash-mint config.rs](../../crates/ehash-mint/src/config.rs) — configuration schema
- [ehash-mint keyset/state.rs](../../crates/ehash-mint/src/keyset/state.rs) — state machine impl
