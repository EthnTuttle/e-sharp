---
title: "ADR: e# Mobile Companion App Architecture"
type: plan
format: adr
sources:
  - .wiki/wiki/concepts/remote-connectivity-options.md
  - .wiki/wiki/concepts/cashu-nut-compliance-checklist.md
  - .wiki/wiki/concepts/share-tokenization-landscape.md
  - .wiki/wiki/references/cashu-nut-specification-reference.md
  - .wiki/wiki/concepts/bolt12-vs-lnurl-receive-rails.md
  - .wiki/output/plan-iroh-transport-ehash-2026-06-02.md
  - .wiki/output/assess-ehash-2026-06-05.md
  - ~/.wiki/topics/rust-multi-platform/wiki/concepts/mobile-ffi-decision-tree.md
  - ~/.wiki/topics/rust-multi-platform/wiki/concepts/ios-xcframework-aar-pipeline.md
  - ~/.wiki/topics/rust-multi-platform/wiki/concepts/ui-framework-decision.md
generated: 2026-06-06
---

# ADR: e# Mobile Companion App Architecture

> A mobile app that connects to a running e# daemon via Iroh, configures it, and
> acts as the miner's Cashu wallet for ehash share tokens. The UX is: scan one
> QR code after setup → daemon is configured and mining → tokens arrive on phone.

## Status

Proposed

---

## ADR-1: Build from scratch with Rust core + native Android UI (not a Minibits fork)

### Context

The mobile app's primary function is **not** "be a general Cashu wallet." It is:

1. Connect to an e# daemon over Iroh (P2P, NAT-traversing)
2. Configure the daemon (hpub, upstream JDC, mining parameters)
3. Receive ehash share tokens as they're issued
4. Display mining-specific state (difficulty tranches, keyset lifecycle, hashrate)
5. Melt tokens to Lightning

Minibits is a React Native + cashu-ts wallet designed for general multi-mint
Cashu usage. Forking it means inheriting:
- A TypeScript Cashu library (cashu-ts) with no Iroh support
- React Native's native bridge overhead for crypto operations
- UI patterns designed for general ecash (send/receive/contacts), not mining
- No shared code with the ehash-mint Rust codebase

Meanwhile, the Cashu ecosystem already provides:
- **cdk-ffi** (UniFFI): official Rust Cashu wallet bindings for Swift and Kotlin
- **cdk-swift** / **cdk-kotlin**: maintained packages (updated June 2026)
- The same CDK crate that ehash-mint uses internally

And the ehash ecosystem already has:
- Iroh embedded in ehash-mint (Phase 4 of the iroh transport plan)
- `irpc` typed RPC services for daemon control
- Ed25519 NodeId-based mutual authentication

### Options

**Option A: Fork Minibits (React Native + cashu-ts)**
- Pros: Existing multi-mint UX, Lightning send/receive, Nostr contacts, app
  store presence, large cashu-ts feature set
- Cons: Must add Iroh transport (no JS/RN bindings exist — would need a native
  module wrapping Rust anyway), deviation from fork so extreme it's effectively
  a rewrite, no code sharing with ehash-mint, cashu-ts has no ehash custom
  payment method support, double-encryption of state that already lives in Rust

**Option B: React Native UI + Rust core via JSI bridge**
- Pros: React Native ecosystem for UI, Rust core for crypto/networking
- Cons: JSI bridge maintenance burden (not UniFFI — bespoke), two build
  systems (Metro + Cargo), RN's Android overhead for what's an Android-only app
  initially, no mature RN-to-Rust bridge pattern for async streaming (irpc logs)

**Option C: Native Kotlin UI + Rust core via UniFFI (CDK + Iroh)**
- Pros: Single-platform simplicity (Android first), proven pattern (BDK-RN,
  LDK-Node, cdk-kotlin all use UniFFI), shares cdk/iroh code with ehash-mint,
  Jetpack Compose is production-grade, full async support (suspend fns), no
  bridge layer between two JS runtimes, smallest binary size
- Cons: No iOS without a second UI layer later, Kotlin-only limits contributor
  pool vs TypeScript, must build UI from scratch (no fork shortcuts)

**Option D: Rust UI framework (Dioxus/Slint) for Android**
- Pros: Maximum code sharing (all Rust), single language
- Cons: Per wiki research — "mobile a11y is unsupported across the Rust
  ecosystem in 2026," Dioxus mobile is alpha, Slint Android is stable but
  license-encumbered, no production Cashu mobile app uses this pattern, IME
  support broken in egui

### Decision

**Option C: Native Kotlin + Rust core (CDK + Iroh) via UniFFI.**

Rationale:
1. **CDK-Kotlin already exists and is maintained** — the wallet NUT
   implementation is free
2. **Iroh has Rust-native async** — streaming RPCs (log streams, token
   notifications, keyset state changes) map cleanly to Kotlin coroutines via
   UniFFI's async→suspend translation
3. **Code sharing is structural** — the mobile app's `ehash-core` crate can
   import the same CDK types, irpc service definitions, and ehash protocol
   messages that the daemon uses. No reimplementation.
4. **Android-first is justified** — Minibits's NFC feature is Android-only, the
   mining hardware audience skews Android, and iOS can follow later using the
   same Rust core + cdk-swift
5. **Jetpack Compose is the modern Android default** — Material 3, reactive UI,
   well-documented, strong async (Flow/coroutine) integration
6. **The "fork deviation" problem is fatal** — the app's core differentiator
   (Iroh daemon control, mining-specific UX, ehash custom payment method) has
   zero overlap with Minibits. A fork would be throw-away scaffolding.

### Consequences

- Must learn/maintain Kotlin + Jetpack Compose (not TypeScript)
- Must maintain the UniFFI binding layer (build pipeline, version sync)
- iOS support requires a separate SwiftUI shell later (same Rust core)
- No app store shortcuts from an existing fork
- Gains: shared Rust types with daemon, proven CDK wallet logic, native
  streaming over Iroh, smallest possible trust surface (same crypto code as mint)

---

## ADR-2: Architecture — single `ehash-mobile-core` Rust crate exposed via UniFFI

### Context

The mobile app needs three capabilities:
1. **Iroh transport** — connect to daemon by NodeId, NAT-traverse, stream RPCs
2. **CDK wallet** — Cashu token operations (receive, hold, swap, melt)
3. **ehash protocol** — custom payment method, difficulty tranche awareness,
   keyset lifecycle state interpretation

These all exist as Rust crates in the ehash workspace already. The question is
how to package them for mobile.

### Options

**Option A: Expose each crate individually (cdk-kotlin + iroh-kotlin + ehash-kotlin)**
- Three UniFFI surfaces, three version-sync problems, Kotlin app orchestrates

**Option B: Single facade crate (`ehash-mobile-core`) that composes internally**
- One UniFFI surface, one version, internal composition of CDK wallet + Iroh +
  ehash protocol behind a unified API

**Option C: Use cdk-kotlin directly + hand-rolled JNI for Iroh**
- Leverages existing maintained package, but diverges on Iroh integration

### Decision

**Option B: Single `ehash-mobile-core` crate.**

The facade crate:
```
ehash-mobile-core/
├── Cargo.toml          # deps: cdk (wallet), iroh, irpc, ehash-protocol
├── src/
│   ├── lib.rs          # UniFFI exports
│   ├── daemon.rs       # Iroh connection, RPC client, config push
│   ├── wallet.rs       # CDK wallet wrapper (ehash-mint-specific)
│   ├── mining.rs       # Difficulty tranche display, keyset lifecycle
│   └── onboarding.rs   # QR parse → NodeId + hpub → daemon config flow
└── uniffi.toml         # Kotlin binding config
```

The Kotlin app sees ONE library with a cohesive API:
```kotlin
// Onboarding
val session = EhashCore.connectFromQr(qrPayload)  // parses NodeId, connects via Iroh

// Daemon control
session.configureMining(hpub, upstreamJdc)
session.startMining()
val status: MiningStatus = session.getMiningStatus()

// Wallet
val tokens: List<EhashToken> = session.getTokens()
val meltResult = session.meltToLightning(tokens, bolt11Invoice)

// Streaming
session.tokenStream().collect { token -> /* new token received */ }
session.logStream().collect { line -> /* daemon log line */ }
```

### Consequences

- One build artifact (`.aar` with 4 ABI slices) — simpler Gradle integration
- Version is always consistent (one Cargo.toml)
- Must design the facade API carefully — it's the app's entire Rust surface
- Cannot independently update CDK or Iroh without rebuilding the facade
  (acceptable — these are tightly coupled anyway)
- The facade is also usable from Swift later (same UniFFI, different target)

---

## ADR-3: Onboarding flow — QR code encodes Iroh NodeId + connection ticket

### Context

The user experience goal: "scan one QR code after deploying the daemon, and the
phone is configured and mining." The daemon (deployed via Start9 or manual
install) displays a QR code. The phone scans it and everything connects.

### Options

**Option A: QR contains just the Iroh NodeId (32-byte ed25519 pubkey)**
- Phone must discover the daemon via DHT/relay (works but adds latency on first connect)
- No pre-shared secret — must add a pairing step

**Option B: QR contains an Iroh NodeTicket (NodeId + addresses + relay URL)**
- Iroh's native `NodeTicket` format: bech32m-encoded, includes direct addresses
  and relay hints for immediate connection without discovery delay
- Still needs auth — anyone who photographs the QR could connect

**Option C: QR contains NodeTicket + one-time pairing token**
- `ehash-connect://<node_ticket>?pair=<random_token>`
- Daemon generates a single-use token; phone presents it on first connect
- After pairing, phone's NodeId is added to daemon's allowlist
- Subsequent connections authenticated by mutual NodeId (no token needed)

### Decision

**Option C: NodeTicket + one-time pairing token.**

The full QR payload:
```
ehash://connect?ticket=<iroh_node_ticket_bech32m>&pair=<32_byte_hex_token>
```

Flow:
1. User deploys daemon → daemon shows QR on Start9 dashboard / terminal
2. User opens e# mobile app → scans QR
3. App parses NodeTicket, connects to daemon immediately (no discovery delay)
4. App sends `Pair { token, my_node_id, my_hpub }` RPC
5. Daemon verifies token (single-use, expires in 10min), adds phone's NodeId to
   allowlist, stores hpub for mining identity
6. Daemon responds with `PairAck { daemon_config_summary }`
7. App stores the daemon's NodeId persistently — future connections are
   NodeId-authenticated (no token)
8. Daemon starts/resumes mining with the configured hpub

### Consequences

- Single scan completes: Iroh connection + authentication + daemon configuration
- One-time token prevents replay (QR is safe after first use)
- NodeTicket includes relay hints so it works even behind CGNAT on first connect
- The QR is ~200-300 chars (NodeTicket ~180 + pair token ~64 + URI overhead) —
  fits in a standard QR code easily
- Must handle the "QR photographed by attacker" case: 10-minute expiry + single
  use + daemon UI shows "paired with: <phone_node_id_prefix>"
- If phone is lost: daemon has a "revoke paired device" action (removes from allowlist)

---

## ADR-4: Wallet token model — CDK wallet with ehash custom unit + keyset lifecycle awareness

### Context

ehash tokens differ from standard sat-denominated Cashu tokens:
- Denominated in **difficulty tranches** (not fixed sat amounts)
- Keysets have a **lifecycle** (Active → Calculating → Melting → Expired)
- Melt value is determined at keyset calculation time (block reward × share difficulty / total window difficulty)
- Tokens are melt-only to the issuing mint (not transferable between mints in
  the general Cashu sense, though swap within the mint works)

The wallet must present mining-specific information:
- "You have 47 share tokens across 3 difficulty tranches"
- "Keyset #abc123 is in Calculating state — melt value will be determined when
  the current block window closes"
- "Estimated melt value: ~12,450 sats (based on current block reward projection)"

### Options

**Option A: Use CDK wallet as-is with `unit = "ehash"`**
- CDK wallet already handles arbitrary units. Tokens just have unusual
  denominations (difficulty values) and the custom payment method.
- Mining-specific display is purely UI-layer interpretation of keyset metadata.

**Option B: Extend CDK wallet with ehash-specific lifecycle tracking**
- Add a `KeysetLifecycleTracker` that subscribes to NUT-17 WebSocket updates
  from the mint for keyset state changes, interprets lifecycle transitions, and
  computes estimated melt values.

### Decision

**Option B: CDK wallet + ehash lifecycle tracker.**

The standard CDK wallet handles:
- Token storage, proof management, deterministic secrets (NUT-13)
- Swap operations (NUT-03)
- Melt flow (NUT-05) via the custom ehash payment method
- State checks (NUT-07)
- DLEQ verification (NUT-12)
- WebSocket subscriptions (NUT-17)

The ehash-specific extension adds:
- Subscribes to keyset state changes via NUT-17 (or Iroh RPC to the mint)
- Maps keyset_id → lifecycle state (Active/Calculating/Melting/Expired)
- Groups tokens by difficulty tranche for display
- Computes estimated melt value from current mining state
- Auto-melts when keysets enter Melting state (configurable)

### Consequences

- The wallet logic is mostly CDK-standard — NUT compliance is free
- Mining-specific intelligence lives in a thin layer above CDK
- Auto-melt feature means the phone can be passive after onboarding
  (tokens arrive → lifecycle matures → auto-melt to Lightning)
- NUT-17 WebSocket or Iroh RPC for real-time updates (Iroh preferred since the
  connection already exists for daemon control)

---

## ADR-5: Communication topology — Iroh for everything (daemon control + mint wallet)

### Context

The phone talks to two logical services:
1. The **ehash daemon** (JDC process) — for mining config, start/stop, status, logs
2. The **ehash mint** — for Cashu wallet operations (token receipt, melt, state)

Both run on the same machine. Both already have (or will have) Iroh endpoints.
The question is whether the wallet talks to the mint over standard HTTPS (Cashu
API) or over Iroh.

### Options

**Option A: Iroh for daemon control, HTTPS for mint wallet operations**
- Standard Cashu HTTP API for wallet — any Cashu wallet could connect
- Iroh only for the non-standard daemon control RPCs
- Two connection paths from phone

**Option B: Iroh for both daemon and mint**
- Phone connects to both NodeIds (daemon + mint) over Iroh
- Mint exposes Cashu API equivalents as irpc service methods
- Single transport layer, single NAT-traversal mechanism

**Option C: Iroh to daemon only; daemon proxies mint requests internally**
- Phone connects to daemon; daemon forwards wallet requests to co-located mint
- Phone has one connection; daemon is the gateway
- Mint doesn't need to know about the phone at all

### Decision

**Option C: Iroh to daemon, daemon proxies mint operations.**

Rationale:
1. **Single connection from phone** — simplest UX, one NodeId to manage
2. **Daemon is already co-located with mint** — localhost Cashu API calls are
   trivial and add no latency
3. **Daemon can enrich responses** — combine mining status + wallet state in one
   RPC response (no cross-service client-side join)
4. **Token delivery is push-based** — daemon knows when it issues tokens to the
   paired hpub and can push them to the phone immediately over the existing Iroh
   stream, rather than the phone polling the mint
5. **Security** — mint doesn't need a public Iroh endpoint; only the daemon is
   phone-accessible. Reduces attack surface.

The irpc service on the daemon:
```rust
#[irpc::service]
trait EhashMobileService {
    // Daemon control
    async fn pair(req: PairRequest) -> PairAck;
    async fn get_mining_status() -> MiningStatus;
    async fn update_config(config: MiningConfig) -> Result<()>;
    #[server_streaming]
    async fn stream_logs(filter: LogFilter) -> LogLine;

    // Wallet (proxied to mint)
    async fn get_tokens() -> TokenBalance;
    async fn melt(req: MeltRequest) -> MeltResult;
    async fn get_keyset_states() -> Vec<KeysetState>;
    #[server_streaming]
    async fn token_notifications() -> TokenEvent;  // push: new token, keyset state change, melt complete
}
```

### Consequences

- Daemon becomes the phone's sole gateway — single point of failure, but the
  daemon IS the mining operation (if it's down, nothing works anyway)
- The mint stays purely server-side with no mobile-facing surface
- Token push notifications are instant (no polling, no WebSocket to mint)
- Future: if user runs multiple daemons, each has its own Iroh NodeId and the
  phone manages a list of paired daemons
- Trade-off: non-standard — this wallet can't connect to arbitrary Cashu mints.
  That's acceptable because ehash tokens are inherently mint-specific.

---

## ADR-6: Android UI framework — Jetpack Compose with Material 3

### Context

Given ADR-1 (native Kotlin), the UI framework choice is between the legacy View
system and Jetpack Compose.

### Decision

**Jetpack Compose + Material 3.** Non-controversial — it's Google's recommended
approach for new Android apps since 2021, has full production maturity, and
integrates cleanly with Kotlin coroutines + Flow for reactive state from the
Rust core's async streams.

Key UI screens:
1. **Onboarding** — camera permission → QR scan → connecting animation → success
2. **Dashboard** — mining status (hashrate, shares submitted, uptime), token
   balance summary, keyset lifecycle indicators
3. **Tokens** — grouped by difficulty tranche, estimated melt values, lifecycle
   state badges, melt action
4. **Settings** — daemon connection status, paired device info, auto-melt toggle,
   Lightning destination (BOLT12 offer for melt payouts)
5. **Logs** — streaming daemon log viewer (filterable by service)

### Consequences

- Modern reactive UI with minimal boilerplate
- Kotlin coroutine Flows map naturally to UniFFI's streaming callbacks
- Material 3 dynamic color theming gives native Android feel
- minSdk 26 (Android 8.0) covers 95%+ of devices

---

## Implementation Roadmap (Summary)

### Phase 1: Rust core scaffold
- Create `crates/ehash-mobile-core/` in the workspace
- Integrate: CDK wallet (unit="ehash"), Iroh endpoint, irpc client
- Define `EhashMobileService` trait (shared with daemon)
- UniFFI bindings → generate Kotlin package
- Validate: Kotlin unit test connects to mock daemon

### Phase 2: Daemon-side service
- Add `EhashMobileService` implementation to ehash-jdc (or a sidecar)
- QR code generation (NodeTicket + pair token)
- Pairing flow with NodeId allowlist
- Token push notifications when mint issues to paired hpub
- Proxy wallet operations to co-located mint HTTP API

### Phase 3: Android app shell
- Jetpack Compose project with Gradle consuming the AAR
- Onboarding flow (QR scan → pair)
- Dashboard with mining status
- Token list with tranche grouping

### Phase 4: Wallet operations
- Melt flow (select tokens → melt to Lightning)
- Auto-melt on keyset lifecycle transition
- Token balance notifications
- Keyset lifecycle visualization

### Phase 5: Polish + release
- Error handling and offline resilience (daemon unreachable states)
- Backup/restore (NUT-13 deterministic secrets + paired daemon re-pairing)
- APK signing, Play Store listing or F-Droid / Zapstore distribution
- Integration tests (full pipeline: daemon mining → token issued → phone receives → melt)

---

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| UniFFI async→Kotlin suspend has edge cases | Pre-1.0 UniFFI | Pin UniFFI version; BDK-RN and cdk-kotlin prove it works at scale |
| Iroh 1.0-rc API changes before stable | Pre-release iroh | Pin exact version; facade crate isolates app from iroh API |
| Daemon-as-proxy adds coupling | ADR-5 decision | Keep irpc service interface minimal; wallet operations are just HTTP forwards internally |
| QR pairing token security | ADR-3 | Single-use + 10min expiry + daemon shows paired device. Revocation available. |
| CDK wallet crate churn | Active development | Pin CDK version; `ehash-mobile-core` facade insulates app |
| Binary size (Rust + Iroh + CDK) | Typical Rust mobile ~5-8MB per ABI | Release profile optimizations (LTO, panic=abort, opt-level=z, strip). Acceptable for a dedicated app. |
| No iOS initially | ADR-1 consequence | Same Rust core works with cdk-swift + SwiftUI later. Not blocked. |

## Open Questions

- Should the daemon-side service live in ehash-jdc (where mining state lives) or
  ehash-mint (where tokens live)? Likely JDC with mint proxy, but needs design.
- Should auto-melt target a configured BOLT12 offer (set during onboarding) or
  require manual melt each time?
- Should the QR code also encode a human-readable daemon name for multi-daemon
  management?
- Play Store vs F-Droid vs Zapstore for distribution?

## Sources Consulted

- [Remote Connectivity: SSH vs Iroh](.wiki/wiki/concepts/remote-connectivity-options.md) — Iroh endpoint placement, irpc typed RPC pattern
- [Plan: Iroh Transport Integration](.wiki/output/plan-iroh-transport-ehash-2026-06-02.md) — Phases 1-4, daemon iroh endpoint design
- [Cashu NUT Compliance Checklist](.wiki/wiki/concepts/cashu-nut-compliance-checklist.md) — wallet-side NUTs (13, 16, 18, 26, 27)
- [Share Tokenization Landscape](.wiki/wiki/concepts/share-tokenization-landscape.md) — ehash token model, keyset lifecycle, difficulty tranches
- [Cashu NUT Specification Reference](.wiki/wiki/references/cashu-nut-specification-reference.md) — NUT registry, wallet-only NUTs
- [BOLT12 vs LNURL Receive Rails](.wiki/wiki/concepts/bolt12-vs-lnurl-receive-rails.md) — melt destination options
- [Repo Assessment](.wiki/output/assess-ehash-2026-06-05.md) — mobile wallet identified as market gap
- [Mobile FFI Decision Tree](~/.wiki/topics/rust-multi-platform/wiki/concepts/mobile-ffi-decision-tree.md) — UniFFI as default, CDK/BDK/LDK prove pattern
- [UI Framework Decision](~/.wiki/topics/rust-multi-platform/wiki/concepts/ui-framework-decision.md) — "AAA mobile = native + UniFFI core"
- [xcframework + AAR Pipeline](~/.wiki/topics/rust-multi-platform/wiki/concepts/ios-xcframework-aar-pipeline.md) — cargo-ndk, AAR packaging, size optimization
- [cdk-ffi / cdk-kotlin](https://github.com/cashubtc/cdk-kotlin) — official CDK UniFFI Kotlin bindings (active, June 2026)
- [cdk-swift](https://github.com/cashubtc/cdk-swift) — official CDK UniFFI Swift bindings (active, June 2026)
