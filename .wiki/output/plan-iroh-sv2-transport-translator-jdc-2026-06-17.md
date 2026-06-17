---
title: "Plan: Iroh SV2 Transport — Translator↔JDC Connectivity"
type: plan
format: roadmap
sources:
  - output/spec-iroh-unified-connectivity-2026-06-07.md
  - output/spec-sv2-apps-fork-rewrite-2026-06-04.md
  - output/plan-iroh-transport-ehash-2026-06-02.md
  - output/plan-close-deployment-gaps-2026-06-16.md
  - wiki/concepts/remote-connectivity-options.md
  - https://github.com/average-gary/sv2-apps/tree/feat/iroh-transport
generated: 2026-06-17
---

# Plan: Iroh SV2 Transport -- Translator<->JDC Connectivity

## Executive Summary

This plan delivers NAT-traversal-capable SV2 mining transport between the Translator and JDC by cherry-picking Gary's iroh transport infrastructure from `average-gary/sv2-apps@feat/iroh-transport` into the ehash fork. The JDC gains an Iroh listener (accepting downstream SV2 connections over QUIC), and the Translator gains an Iroh connector (dialing JDC over QUIC instead of raw TCP). Both components remain backward-compatible with TCP via the `iroh-transport` Cargo feature gate.

---

## Architecture Decisions

### ADR-1: Cherry-pick Gary's code vs. build from ehash-iroh

**Context:** The ehash-iroh crate already has Iroh primitives (IrohDuplex, IrohEndpoint, ALPN). Gary's branch adds a full SV2-aware transport layer with trait abstractions, Noise-over-QUIC, and admission control.

**Options:**
1. Extend ehash-iroh to handle SV2 transport
2. Cherry-pick Gary's stratum-apps code into the fork
3. Hybrid: use ehash-iroh's endpoint, wrap with Gary's traits

**Decision:** Cherry-pick Gary's code wholesale into `forks/sv2-apps/stratum-apps/src/network_helpers/iroh/`. Keep ehash-iroh focused on RPC/GUI.

**Consequences:**
- Clear separation: stratum-apps handles SV2 mining transport; ehash-iroh handles application-layer RPC
- Gary's code stays close to upstream, easing future rebases
- Two Iroh dependency sites (stratum-apps + ehash-iroh) must stay version-aligned

### ADR-2: Double encryption (Noise NX inside QUIC TLS)

**Context:** QUIC provides TLS 1.3 encryption. SV2 requires Noise NX for authority-key authentication. Running both means double encryption overhead.

**Options:**
1. Strip Noise NX when using Iroh (trust QUIC TLS alone)
2. Keep Noise NX inside QUIC (defense in depth)
3. Make it configurable

**Decision:** Keep double encryption. Noise NX and QUIC TLS serve different trust models -- Noise NX authenticates the SV2 pool authority key; QUIC TLS authenticates the Iroh node identity. Both are needed.

**Consequences:**
- ~5-10% CPU overhead on mining connections (negligible vs. hash computation)
- SV2 protocol correctness preserved regardless of transport
- No changes needed to existing SV2 message framing

### ADR-3: Feature-gated behind `iroh-transport`

**Context:** Iroh adds ~15 transitive dependencies. Not all deployments need NAT traversal (e.g., LAN mining).

**Options:**
1. Always compile Iroh support
2. Feature-gate it
3. Separate binary

**Decision:** Feature-gate behind `#[cfg(feature = "iroh-transport")]` in stratum-apps, matching Gary's approach. Enable by default in ehash builds.

**Consequences:**
- LAN-only deployments can compile without Iroh
- CI must test both with and without the feature
- Config files conditionally include `[iroh]` section

### ADR-4: Transport trait abstraction

**Context:** Gary introduces `Sv2Connector` / `Sv2Listener` traits that abstract TCP vs. Iroh. The ehash JDC and Translator currently hardcode TCP.

**Options:**
1. Keep hardcoded TCP alongside hardcoded Iroh (cfg-switched)
2. Adopt Gary's trait abstractions fully
3. Thin shim that just adds Iroh without traits

**Decision:** Adopt Gary's trait abstractions (`Sv2Connector`, `Sv2Listener`, `Sv2Target`, `ConnPair<M>`). This aligns with upstream direction and enables future transports (Tor, WireGuard).

**Consequences:**
- Existing TCP code paths refactored to implement traits
- `transport.rs` (~860 lines) becomes the transport dispatch layer
- JDC and Translator use `Sv2Target` enum in config instead of raw socket addresses

---

## Implementation Phases

### Phase 1: Cherry-pick Iroh Infrastructure into stratum-apps

**Goal:** Land Gary's ~5200-line iroh transport module as an additive, non-breaking change.

**Tasks:**

| # | Task | Files Affected |
|---|------|----------------|
| 1.1 | Add `average-gary/sv2-apps` as git remote | (git config) |
| 1.2 | Cherry-pick `bc51e1e2` (iroh transport infrastructure) | `stratum-apps/src/network_helpers/iroh/*.rs`, `stratum-apps/Cargo.toml` |
| 1.3 | Cherry-pick `9084fc70` (port iroh 0.91 -> 1.0.0-rc.0) | `stratum-apps/src/network_helpers/iroh/*.rs` |
| 1.4 | Cherry-pick `c5c35c8e` (bump iroh to 1.0.0-rc.1) | `stratum-apps/Cargo.toml` |
| 1.5 | Cherry-pick `4b466c54` (ALPN version constant) | `stratum-apps/src/network_helpers/iroh/alpn.rs` |
| 1.6 | Cherry-pick `b42c3dc2` (drop fallback variants) | `stratum-apps/src/network_helpers/iroh/connector.rs` |
| 1.7 | Cherry-pick `542407aa` (mDNS + mainline DHT discovery) | `stratum-apps/src/network_helpers/iroh/discovery.rs` |
| 1.8 | Cherry-pick `12a49efa` (refresh Cargo.lock) | `Cargo.lock` |
| 1.9 | Cherry-pick `4032ba93` (bump iroh to 1.0.0 stable) | `stratum-apps/Cargo.toml`, lock |
| 1.10 | Add `transport.rs` (~860 lines) with trait definitions | `stratum-apps/src/network_helpers/transport.rs` |
| 1.11 | Wire `mod iroh;` and `pub mod transport;` into `network_helpers/mod.rs` | `stratum-apps/src/network_helpers/mod.rs` |
| 1.12 | Resolve merge conflicts in `Cargo.toml` / `Cargo.lock` | workspace-level |

**Dependencies:** None (additive only).

**Validation:**
- `cargo check -p stratum-apps --features iroh-transport` compiles cleanly
- `cargo check -p stratum-apps` (without feature) still compiles
- New files appear under `stratum-apps/src/network_helpers/iroh/`: admission.rs, alpn.rs, config.rs, connection.rs, connector.rs, discovery.rs, duplex.rs, endpoint.rs, identity.rs, listener.rs, mod.rs, noise_iroh_stream.rs, metrics.rs

**Estimated effort:** 2-3 hours (mostly conflict resolution in Cargo files)

---

### Phase 2: Bump iroh to 1.0.0 Stable + Align ehash-iroh

**Goal:** Unify the workspace on iroh 1.0.0 stable (no more rc.1).

**Tasks:**

| # | Task | Files Affected |
|---|------|----------------|
| 2.1 | Verify stratum-apps already at 1.0.0 (from Phase 1 cherry-pick `4032ba93`) | `forks/sv2-apps/stratum-apps/Cargo.toml` |
| 2.2 | Bump `ehash-iroh` from `iroh = "1.0.0-rc.1"` to `iroh = "1.0.0"` | `crates/ehash-iroh/Cargo.toml` |
| 2.3 | Check for breaking API changes between rc.1 and 1.0.0 | `crates/ehash-iroh/src/*.rs` |
| 2.4 | Update workspace `Cargo.lock` | root `Cargo.lock` |
| 2.5 | Verify ehash-iroh tests pass | `crates/ehash-iroh/` |

**Dependencies:** Phase 1 complete.

**Validation:**
- `cargo build --workspace` succeeds with single iroh version in lock file
- `cargo test -p ehash-iroh` passes
- `grep -r "iroh.*rc" Cargo.toml Cargo.lock` returns no hits

**Estimated effort:** 30 minutes (Gary's commit 4032ba93 confirmed no source changes needed for 1.0.0)

---

### Phase 3: Wire JDC Downstream to Accept Iroh SV2 Connections

**Goal:** JDC listens on both TCP and Iroh for incoming Translator connections.

**Context:** Gary's commit `843525c3` adds Iroh listener + outbound to the upstream JDC. However, the ehash-dev JDC (`forks/sv2-apps/miner-apps/jd-client/`) has heavily diverged: it integrates ehash-mint client, share reporting to hpub, pubkey store, and custom config. This commit **cannot be cherry-picked cleanly** -- it requires manual adaptation.

**Tasks:**

| # | Task | Files Affected |
|---|------|----------------|
| 3.1 | Study Gary's `843525c3` diff to understand JDC Iroh integration pattern | reference only |
| 3.2 | Add `iroh-transport` feature to `miner-apps/jd-client/Cargo.toml` | `miner-apps/jd-client/Cargo.toml` |
| 3.3 | Add `[iroh]` config section to JDC config struct | `miner-apps/jd-client/src/lib/mod.rs` (config parsing) |
| 3.4 | Create `IrohSv2Listener` in JDC startup alongside existing TCP listener | `miner-apps/jd-client/src/lib/mod.rs` (listener setup) |
| 3.5 | Spawn Iroh accept loop that feeds into existing downstream handler | `miner-apps/jd-client/src/lib/mod.rs` |
| 3.6 | Publish JDC's Iroh NodeId + NodeAddr to config/logs for Translator discovery | `miner-apps/jd-client/src/lib/mod.rs` |
| 3.7 | Preserve existing ehash-mint client, share-reporting, pubkey-store logic | verify no regressions |
| 3.8 | Add JDC config example with `[iroh]` section | `miner-apps/jd-client/jdc-config-ehash-iroh-example.toml` |

**Key adaptation notes:**
- Gary's JDC uses a simple `while let Some((conn, peer)) = listener.accept().await` loop
- ehash-dev's JDC has a more complex downstream acceptance path with ehash-specific handshake extensions
- The Iroh accept must produce the same `(Receiver<EitherFrame>, Sender<EitherFrame>)` pair that TCP acceptance currently yields
- `ConnPair<M>` from transport.rs maps directly to this pattern

**Dependencies:** Phase 1 and Phase 2 complete.

**Validation:**
- JDC starts and logs both TCP and Iroh listening addresses
- JDC prints its NodeId on startup (for Translator configuration)
- `cargo test -p jd-client --features iroh-transport` passes
- Manual test: connect to JDC's Iroh endpoint with a test client

**Estimated effort:** 4-6 hours (manual adaptation of diverged code)

---

### Phase 4: Wire Translator Upstream to Dial JDC over Iroh

**Goal:** Translator connects to JDC via Iroh QUIC instead of (or in addition to) raw TCP.

**Context:** Gary's commit `acd43c68` adds Iroh outbound to the Translator. The ehash Translator (`forks/sv2-apps/miner-apps/translator/src/sv2/upstream/mod.rs`) currently does:
```rust
match tokio::time::timeout(TCP_CONNECT_TIMEOUT, TcpStream::connect(resolved_addr)).await {
    // ...
    result = connect_with_noise(socket, Some(upstream.authority_pubkey)) => { ... }
}
```
This commit should cherry-pick more cleanly since the Translator has fewer ehash-specific modifications than the JDC.

**Tasks:**

| # | Task | Files Affected |
|---|------|----------------|
| 4.1 | Attempt cherry-pick of `acd43c68` onto ehash-dev | `miner-apps/translator/` |
| 4.2 | Add `iroh-transport` feature to `miner-apps/translator/Cargo.toml` | `miner-apps/translator/Cargo.toml` |
| 4.3 | Add `[iroh]` config section: `upstream_node_id`, `upstream_node_addr` | `miner-apps/translator/src/sv2/upstream/mod.rs` |
| 4.4 | Replace/augment TCP connect path with `IrohSv2Connector::connect(Sv2Target::Iroh { ... })` | `miner-apps/translator/src/sv2/upstream/mod.rs` |
| 4.5 | Add `PreferTransport` config option (Tcp / Iroh / IrohWithTcpFallback) | config struct |
| 4.6 | Wire Iroh endpoint identity (persistent across restarts) | `miner-apps/translator/src/main.rs` or lib init |
| 4.7 | Add Translator config example with `[iroh]` section | `miner-apps/translator/translator-config-ehash-iroh-example.toml` |

**Key integration point in `upstream/mod.rs`:**
```rust
// Before (TCP only):
let socket = TcpStream::connect(resolved_addr).await?;
let (receiver, sender) = connect_with_noise(socket, Some(authority_pubkey)).await?;

// After (transport-abstracted):
let target = match config.prefer_transport {
    PreferTransport::Iroh => Sv2Target::Iroh {
        endpoint_id: config.upstream_node_id,
        endpoint_addr: config.upstream_node_addr,
        authority_pubkey: config.authority_pubkey,
    },
    PreferTransport::Tcp => Sv2Target::Tcp {
        addr: resolved_addr,
        authority_pubkey: config.authority_pubkey,
    },
};
let (conn_pair, _peer) = connector.connect(target).await?;
```

**Dependencies:** Phase 1, Phase 2 complete. Phase 3 needed for end-to-end testing but not compilation.

**Validation:**
- `cargo build -p translator --features iroh-transport` compiles
- Translator connects to JDC over Iroh when configured (requires Phase 3 JDC running)
- Translator falls back to TCP when Iroh is unavailable (if configured for fallback)
- Share submission works end-to-end over Iroh transport

**Estimated effort:** 2-4 hours (cleaner cherry-pick than Phase 3)

---

### Phase 5: Integration Tests + Dev Environment

**Goal:** Automated verification that Translator<->JDC communication works over Iroh.

**Tasks:**

| # | Task | Files Affected |
|---|------|----------------|
| 5.1 | Adapt Gary's integration test commit `7a9982d0` | `forks/sv2-apps/integration-tests/` |
| 5.2 | Add Iroh transport test fixture (JDC + Translator in-process) | `integration-tests/src/` |
| 5.3 | Test: Translator dials JDC over Iroh, submits shares | new test file |
| 5.4 | Test: Multiple Translators connect to single JDC Iroh endpoint | new test file |
| 5.5 | Test: JDC accepts both TCP and Iroh connections simultaneously | new test file |
| 5.6 | Update ehash dev environment configs (hashboard wizard) to offer Iroh option | `hashboard/` config templates |
| 5.7 | Document Iroh config in setup wizard flow | hashboard wizard code |

**Dependencies:** Phases 1-4 complete.

**Validation:**
- `cargo test --features iroh-transport` -- integration tests pass
- Dev environment can be started with Iroh transport via wizard
- CI pipeline includes `iroh-transport` feature in test matrix

**Estimated effort:** 3-4 hours

---

## Risks & Mitigations

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| Cherry-pick conflicts in Cargo.toml/Cargo.lock | High | Low | Resolve manually; workspace deps are well-understood |
| JDC integration (Phase 3) conflicts with ehash-mint/share-reporting code | High | Medium | Don't cherry-pick; manually adapt from Gary's diff as reference |
| iroh 1.0.0 has breaking changes vs. rc.1 in ehash-iroh | Low | Low | Gary's commit 4032ba93 confirms no source changes needed |
| Iroh endpoint discovery fails behind corporate NATs | Medium | Medium | mDNS + mainline DHT discovery (commit 542407aa) handles most cases; relay fallback exists in iroh |
| Double Noise NX + QUIC TLS causes latency on reconnect | Low | Low | Mining connections are long-lived; handshake cost is one-time |
| Feature gate leaks: code compiles with feature but not without | Medium | Low | CI tests both configurations; catch early |
| Gary's branch rebases or force-pushes | Low | Medium | Pin cherry-picks to specific SHAs; maintain local branch |

---

## Open Questions

1. **Relay policy:** Should ehash run its own iroh relay node, or rely on n0's public relays? (Affects latency and privacy for miners behind strict NATs.)

2. **Discovery mechanism for Translator finding JDC:** Is NodeId+NodeAddr in config sufficient, or do we want DNS-based discovery (e.g., `_iroh._udp.jdc.ehash.dev` SRV records)?

3. **Connection supervision:** When Iroh connection drops, should Translator retry Iroh or fall back to TCP? What's the retry/backoff policy?

4. **Metrics integration:** Gary's code has `metrics.rs` -- should these feed into ehash's existing Prometheus/metrics stack?

5. **ehash-iroh unification (future):** Long-term, should ehash-iroh's `IrohEndpoint` be shared with stratum-apps' endpoint (single Iroh node identity per machine), or should they remain independent?

---

## Cherry-Pick Reference

### Infrastructure commits (Phase 1, in order):

```
bc51e1e2  stratum-apps: add iroh transport infrastructure
9084fc70  port from iroh 0.91 to 1.0.0-rc.0
c5c35c8e  bump iroh to 1.0.0-rc.1
4b466c54  ALPN version constant
b42c3dc2  drop fallback variants
542407aa  mDNS + mainline DHT discovery
12a49efa  refresh Cargo.lock after rebase
4032ba93  bump iroh 1.0.0-rc.1 -> 1.0.0 stable
```

### App-level commits (Phases 3-5, adapt manually):

```
acd43c68  translator: add iroh transport for outbound pool dial
843525c3  jd-client: add iroh transport for listener and outbound dials
7a9982d0  integration-tests: add iroh transport fixtures and tests
```

### Source remote:

```bash
git remote add average-gary https://github.com/average-gary/sv2-apps.git
git fetch average-gary feat/iroh-transport
```

---

## Sources Consulted

- `average-gary/sv2-apps@feat/iroh-transport` (commit `4032ba93`, 13 iroh commits)
- `forks/sv2-apps/` ehash-dev branch (5 custom commits on v0.4.0)
- `crates/ehash-iroh/` (existing RPC/GUI iroh layer)
- `forks/sv2-apps/stratum-apps/src/network_helpers/` (current TCP-only state)
- `forks/sv2-apps/miner-apps/jd-client/src/lib/mod.rs` (JDC downstream listener)
- `forks/sv2-apps/miner-apps/translator/src/sv2/upstream/mod.rs` (Translator upstream connect)
- output/spec-iroh-unified-connectivity-2026-06-07.md
- output/spec-sv2-apps-fork-rewrite-2026-06-04.md
- output/plan-iroh-transport-ehash-2026-06-02.md
- output/plan-close-deployment-gaps-2026-06-16.md
- wiki/concepts/remote-connectivity-options.md
