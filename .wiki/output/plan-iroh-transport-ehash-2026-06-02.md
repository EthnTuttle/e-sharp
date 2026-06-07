---
title: "Plan: Integrate iroh transport from average-gary/sv2-apps into ehash"
type: plan
format: roadmap
sources:
  - .wiki/wiki/concepts/reverse-proxy-and-network-exposure.md
  - .wiki/wiki/concepts/secrets-management.md
  - .wiki/wiki/topics/ehash-deployment-playbook.md
  - forks/sv2-apps (feat/iroh-transport branch)
generated: 2026-06-02
---

# Plan: Integrate iroh transport into ehash

> Generated from [e# repo wiki](.wiki/_index.md) + direct analysis of `average-gary/sv2-apps@feat/iroh-transport` (13 iroh-specific commits, 5,184 new lines in `stratum-apps/src/network_helpers/iroh/`)

## Executive Summary

Cherry-pick the iroh transport infrastructure from `average-gary/sv2-apps@feat/iroh-transport` onto ehash's `ehash-dev` branch, then extend `ehash-mint` to accept iroh connections alongside TCP. This enables home miners behind NAT/CGNAT to connect without port forwarding — iroh provides QUIC-based transport with automatic NAT traversal, mDNS/DHT discovery, and relay fallback, all authenticated by Ed25519 NodeIds before any SV2 bytes flow.

The mint↔JDC link also gets iroh support for future split-host deployment flexibility, though initially they remain co-located.

## Architecture Decisions

### Decision 1: Cherry-pick rather than full rebase

**Context**: `feat/iroh-transport` is 533 commits ahead of upstream `main`, but ehash-dev has 10 JDC-specific commits (ShareReport, MintConnectionSetup, ChainTipUpdate, solo mining). The JDC `channel_manager/mod.rs` alone has +762/-424 lines of changes on the iroh branch that would conflict heavily.

**Options considered**:
- Full rebase of ehash-dev onto feat/iroh-transport — resolves all upstream changes but means resolving massive JDC conflicts now
- Cherry-pick just the iroh infrastructure commits — minimal conflict surface (only `Cargo.lock`)
- Wait for upstream merge — delays indefinitely

**Decision**: Cherry-pick the 7 iroh-specific commits (infrastructure + per-app integration) onto ehash-dev. The stratum-apps iroh modules (`network_helpers/iroh/`, `transport.rs`, `noise_generic_stream.rs`) are entirely new files with no overlap. Per-app integration commits will need adaptation since ehash-dev's JDC diverges.

**Consequences**: Must manually wire iroh into ehash-jdc rather than taking the upstream JDC integration verbatim. The translator integration cherry-picks cleanly.

### Decision 2: Iroh for both external miners AND mint↔JDC

**Context**: The mint currently uses a custom `NoiseSv2Listener` (TCP-only, direct Noise NX handshake). The JDC connects to it over localhost.

**Decision**: Add iroh as an alternative listener transport in ehash-mint, feature-gated. This gives:
- Home miners → iroh → Translator → iroh → JDC (NAT traversal)
- JDC → iroh → ehash-mint (uniform transport, split-host ready)
- TCP remains the default and fallback for local/datacenter deployments

**Consequences**: New `iroh` identity key for the mint (alongside existing Noise authority key). The mint's `NoiseSv2Listener` becomes transport-generic: accept from either TCP or iroh QUIC streams, then run Noise NX on top.

### Decision 3: Noise NX retained inside QUIC

**Context**: iroh already provides QUIC encryption + Ed25519 identity at transport layer. Gary's branch deliberately runs SV2 Noise NX inside the QUIC stream — double encryption is intentional.

**Decision**: Keep this design. The Noise NX handshake provides SV2 protocol-level authentication (secp256k1 authority pubkey verification), distinct from iroh's transport-level identity. Two layers serve different trust models.

**Consequences**: No simplification of the Noise handshake code. The `NoiseGenericStream<S>` abstraction (generic over `AsyncRead+AsyncWrite`) handles this cleanly — works over TCP or iroh `IrohDuplex`.

### Decision 4: Feature-gated, opt-in

**Context**: The iroh branch gates everything behind `iroh-transport` Cargo feature.

**Decision**: Follow the same pattern. Default builds remain TCP-only. Enable iroh via:
```toml
[features]
iroh-transport = ["stratum-apps/iroh-transport", "dep:iroh"]
```

**Consequences**: Zero impact on existing dev environment and tests. Iroh testing requires explicit feature activation.

## Implementation Phases

### Phase 1: Cherry-pick iroh infrastructure into stratum-apps (low conflict)

**Goal**: Get the core iroh transport modules available on ehash-dev without touching any app-level code.

**Tasks**:
- [ ] Cherry-pick `bc51e1e2` (stratum-apps: add iroh transport infrastructure) — only `Cargo.lock` conflict expected, resolve by regenerating
- [ ] Cherry-pick `9084fc70` (port from iroh 0.91 to 1.0.0-rc.0)
- [ ] Cherry-pick `c5c35c8e` (bump iroh to 1.0.0-rc.1)
- [ ] Cherry-pick `4b466c54` (ALPN version constant)
- [ ] Cherry-pick `b42c3dc2` (drop fallback variants)
- [ ] Cherry-pick `542407aa` (wire mDNS + mainline DHT discovery)
- [ ] Regenerate `stratum-apps/Cargo.lock` after all picks
- [ ] Verify `cargo build -p stratum-apps --features iroh-transport` succeeds

**Dependencies**: None — this is pure additive in `stratum-apps/src/network_helpers/`
**Validation**: `cargo check -p stratum-apps --features iroh-transport` compiles clean
**Wiki grounding**: Based on wiki's network-exposure article — iroh replaces the "firewall the Noise port" model with key-based admission at QUIC layer.

### Phase 2: Wire iroh into ehash-translator

**Goal**: The translator (miner-facing) can dial upstream JDC over iroh.

**Tasks**:
- [ ] Cherry-pick `acd43c68` (translator: add iroh transport for outbound pool dial) or manually apply the pattern since ehash-translator may have diverged
- [ ] Add `iroh-transport` feature to `ehash-translator` Cargo.toml
- [ ] Add `[iroh]` section to translator TOML config with `prefer_transport`, `upstream_node_id`
- [ ] Test: translator connects to JDC over iroh in dev environment

**Dependencies**: Phase 1
**Validation**: Integration test — translator dials JDC via iroh NodeId, receives mining jobs

### Phase 3: Wire iroh into ehash-jdc (manual — not cherry-pickable)

**Goal**: JDC accepts downstream connections (from translator) over iroh AND dials upstream pool over iroh.

**Tasks**:
- [ ] Study `843525c3` (jd-client: iroh transport for listener and outbound) for the pattern
- [ ] Adapt ehash-jdc's connection setup to use `CompositeSv2Connector` / `Sv2Target` for upstream pool dial
- [ ] Add iroh listener alongside TCP listener for downstream translator connections
- [ ] Preserve all ehash-specific logic: ShareReport forwarding to mint, MintConnectionSetup, ChainTipUpdate, solo mining mode
- [ ] Add `iroh-transport` feature gate to ehash-jdc
- [ ] Config: `[iroh]` section with `listen_address`, `secret_key_path`, discovery toggles

**Dependencies**: Phase 1, Phase 2 (for E2E testing)
**Validation**: Full pipeline — miner → translator → (iroh) → JDC → pool, with share reports reaching mint

### Phase 4: Add iroh listener to ehash-mint

**Goal**: The mint can accept JDC connections over iroh (not just TCP).

**Tasks**:
- [ ] Make `NoiseSv2Listener` generic over transport: accept from `TcpStream` OR `IrohDuplex`
- [ ] Add `IrohSv2Listener` integration using the same pattern from stratum-apps
- [ ] New config section: `[sv2.iroh]` with `enabled`, `secret_key_path`, `listen_address`, `admission`
- [ ] Identity key management: generate/persist Ed25519 key (leverage iroh's `identity.rs` pattern — atomic write, `0600` perms)
- [ ] Log the mint's NodeId at startup so JDC config can reference it
- [ ] Feature-gate behind `iroh-transport`

**Dependencies**: Phase 1
**Validation**: JDC connects to mint over iroh, share reports flow correctly
**Wiki grounding**: [[secrets-management]] — the new iroh identity key needs the same custody treatment as the Noise authority key (sops-nix, LoadCredential).

### Phase 5: Dev environment integration

**Goal**: `just dev` with iroh transport works end-to-end.

**Tasks**:
- [ ] Add iroh config sections to `.ehash-dev` templates (JDC, translator, mint configs)
- [ ] Add `--features iroh-transport` to dev build commands
- [ ] Dev mode: use mDNS discovery (LAN-only, no external DHT needed)
- [ ] Print NodeIds in dev TUI status panel
- [ ] Smoke test: full pipeline over iroh in `just dev`

**Dependencies**: Phases 1-4
**Validation**: `just dev` starts, miner produces shares, mint issues tokens — all over iroh

### Phase 6: Integration tests

**Goal**: CI coverage for iroh transport paths.

**Tasks**:
- [ ] Cherry-pick `7a9982d0` (integration tests) and adapt for ehash-specific message types
- [ ] Add ehash-specific tests: ShareReport over iroh, BlockFoundReport over iroh, MintConnectionSetup over iroh
- [ ] Test admission policy: whitelist a NodeId, verify rejected NodeIds can't connect
- [ ] Test discovery: mDNS-only environment (no internet) still connects

**Dependencies**: Phases 1-5
**Validation**: `cargo test --features iroh-transport` passes in CI

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| JDC divergence makes cherry-pick of app-level commits impossible | `channel_manager/mod.rs` +762/-424 diff | Manual integration in Phase 3 — take the pattern, not the patch |
| iroh 1.0.0-rc.1 is pre-release, API may break | iroh versioning | Pin exact version; iroh 1.0 final expected soon. The infrastructure abstraction (`Sv2Connector`/`Sv2Listener` traits) insulates app code from iroh API churn |
| MSRV bump (1.85 → 1.91 on feat/iroh-transport) | stratum-apps version | Check if iroh 1.0-rc.1 actually requires 1.91; may be lower. Worst case bump ehash MSRV. |
| Double encryption overhead (Noise inside QUIC) | Deliberate design choice | Acceptable — compute cost is negligible vs mining work. Could add "noise-passthrough" mode later if profiling shows issues |
| New identity key (Ed25519) alongside existing Noise authority key (secp256k1) | Two key types, two trust models | Document clearly: iroh NodeId = transport admission, Noise authority = SV2 protocol auth. Both need custody in secrets-management |
| mDNS/DHT discovery leaks presence | Privacy-sensitive miners | Config: `discovery_dht_enable = false`, `discovery_local_enable = false`, relay-only mode for private operation |

## Open Questions

- Should the ehash-mint's iroh NodeId be derivable from the Noise authority key (single secret), or independent?
- Should the dev environment default to iroh (testing the new path) or TCP (matching production default)?
- Does the `ehash-dev` nix flake need iroh's system dependencies (none expected — pure Rust, but verify)?
- Will `iroh-mainline-address-lookup` (BitTorrent DHT) work in CI environments behind restrictive NAT?

## Cherry-Pick Sequence (reference)

```bash
# From forks/sv2-apps on ehash-dev branch:
git cherry-pick bc51e1e2  # stratum-apps: iroh infrastructure (5,184 lines)
git cherry-pick 9084fc70  # port to iroh 1.0.0-rc.0
git cherry-pick c5c35c8e  # bump to iroh 1.0.0-rc.1
git cherry-pick 4b466c54  # ALPN version constant
git cherry-pick b42c3dc2  # drop fallback variants
git cherry-pick 542407aa  # mDNS + mainline DHT discovery
# Lockfile conflicts resolved after each or at end via cargo update

# App-level (translator only — JDC needs manual work):
git cherry-pick acd43c68  # translator iroh transport

# NOT cherry-pickable (too diverged from ehash-dev JDC):
# 843525c3 — jd-client iroh (apply pattern manually)
# ea382646 — pool iroh (not needed for ehash unless running own pool)
# d25614c7 — jd-server iroh (not needed unless ehash runs own JDS)
```

## Sources Consulted

- `average-gary/sv2-apps@feat/iroh-transport` — 13 commits, full iroh integration for sv2-apps
- [reverse-proxy-and-network-exposure](.wiki/wiki/concepts/reverse-proxy-and-network-exposure.md) — current Noise port exposure model that iroh changes
- [secrets-management](.wiki/wiki/concepts/secrets-management.md) — custody model for the new iroh Ed25519 identity key
- [ehash-deployment-playbook](.wiki/wiki/topics/ehash-deployment-playbook.md) — deployment config structure that gets `[iroh]` sections
- `crates/ehash-mint/src/sv2/noise_listener.rs` — current TCP+Noise listener that needs transport generalization
- iroh.computer — iroh 1.0 documentation (QUIC, NAT traversal, relay, discovery)
