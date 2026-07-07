---
title: "Plan: Android APK — Bitaxe Discovery + Auto-Configure + Full Wallet"
type: plan
format: roadmap
sources:
  - wiki/output/adr-ehash-mobile-app-2026-06-06.md
  - wiki/output/spec-iroh-unified-connectivity-2026-06-07.md
  - wiki/output/spec-ehash-protocol-2026-06-21.md
  - wiki/output/plan-forge-full-wallet-2026-06-17.md
  - wiki/concepts/tranche-difficulty-band-calibration.md
  - wiki/concepts/tranche-configuration-mobile-patterns.md
  - wiki/concepts/remote-connectivity-options.md
generated: 2026-06-30
---

# Plan: Android APK — Bitaxe Discovery + Auto-Configure + Full Wallet

> Generated from [e# repo wiki](.wiki/_index.md) (12 articles consulted)

## Executive Summary

An Android app (Kotlin/Compose + Rust core via UniFFI) that serves as the primary onboarding tool for ehash users with Bitaxe hardware. The app discovers Bitaxes on the local network via mDNS, finds the local ehash Translator via Iroh mDNS (with QR fallback), then auto-configures each Bitaxe to mine through the Translator with the user's hpub identity. After setup, the app becomes the user's full ehash wallet: token balance, keyset lifecycle tracking, and Lightning melt — all over Iroh P2P to the daemon.

## Architecture Decisions

### Decision 1: Bitaxe Discovery via Android NSD (mDNS)

**Context**: Stock AxeOS firmware on Bitaxes advertises via mDNS with a configurable hostname (default: `bitaxe`). The device is discoverable as `{hostname}.local` on the LAN.

**Options considered**:
- Option A: Android NsdManager scanning for `_http._tcp.local.` services
- Option B: Raw UDP multicast mDNS queries
- Option C: ARP scan + HTTP probe on port 80

**Decision**: Option A (NsdManager) with manual IP fallback. NsdManager is the platform-blessed API (available since API 16), handles mDNS resolution natively, and respects Android's multicast lifecycle. Manual IP entry covers devices that don't advertise (custom firmware, different VLAN).

**Consequences**: Requires `ACCESS_WIFI_STATE` permission. Devices must be on the same broadcast domain. Manual IP fallback adds a simple text input + HTTP probe path.

---

### Decision 2: Translator Discovery via Iroh mDNS + QR Fallback

**Context**: The ehash Translator already embeds Iroh with mDNS local discovery enabled (per [remote-connectivity-options](../wiki/concepts/remote-connectivity-options.md)). The phone needs to find the Translator's SV1 listening address to configure Bitaxes.

**Options considered**:
- Option A: Iroh mDNS only (phone embeds Iroh endpoint, discovers Translator NodeId on LAN)
- Option B: QR code pairing only (per existing [mobile ADR](adr-ehash-mobile-app-2026-06-06.md))
- Option C: Both — auto-discover via mDNS, QR fallback for remote/cross-VLAN

**Decision**: Option C. On first launch, the app creates an ephemeral Iroh endpoint and attempts mDNS discovery. If a Translator is found on the LAN, connection is automatic. If not (10-second timeout), the app prompts for QR scan. This gives zero-touch setup on simple home networks while retaining the full QR pairing flow for complex topologies.

**Consequences**: App binary includes Iroh (already needed for daemon communication per ADR-5). Discovery adds ~2-3 seconds to first launch. QR flow is identical to existing ADR-3 spec.

---

### Decision 3: Bitaxe Configuration Target — SV1 to Translator + hpub + worker

**Context**: Bitaxes speak Stratum V1. The ehash Translator accepts SV1 connections and converts to SV2 upstream. The Bitaxe's `pool_user` field carries the miner's hpub identity (per ehash [identity system](spec-ehash-protocol-2026-06-21.md) §2.3).

**Decision**: Configure each Bitaxe with:
- `stratumURL` = Translator's LAN IP
- `stratumPort` = Translator's SV1 listening port (default 3333)
- `stratumUser` = `{hpub}.{device_hostname}` (e.g., `hpub1q08...c57.bitaxe-gamma-01`)
- `stratumPassword` = `x` (unused)

The worker suffix (`{device_hostname}`) enables per-device tracking in the Translator's metrics without affecting token issuance (tokens are keyed to hpub only).

**Consequences**: Bitaxe restarts after configuration (AxeOS auto-restarts on settings change). Tokens arrive within seconds of first share submission. Worker suffix is informational — the ehash protocol strips it during hpub extraction.

---

### Decision 4: Reuse ehash-mobile-core Architecture (per ADR)

**Context**: The [mobile ADR](adr-ehash-mobile-app-2026-06-06.md) specifies Kotlin + Rust core via UniFFI. The `ehash-mobile-core` crate already exists with DaemonConnection, pairing, wallet, and lifecycle modules.

**Decision**: Extend the existing `ehash-mobile-core` crate with a new `bitaxe` module for LAN discovery and AxeOS API interaction. Keep the AxeOS HTTP client in Kotlin (it's simple REST calls to LAN devices, no shared crypto) while Iroh/CDK operations stay in Rust.

**Consequences**: AxeOS API calls are Kotlin-native (OkHttp/Ktor), avoiding UniFFI overhead for simple HTTP. Rust core handles all crypto, Iroh connectivity, and wallet operations. Clean separation: Kotlin owns Android-specific APIs (NSD, HTTP to LAN devices, UI); Rust owns protocol (Iroh, CDK, ehash).

---

### Decision 5: App Distribution — F-Droid + Zapstore + Direct APK

**Context**: The [mobile ADR](adr-ehash-mobile-app-2026-06-06.md) left distribution as an open question.

**Decision**: Direct APK download (GitHub Releases) for v0.1, then F-Droid and Zapstore (Nostr-native app store). Skip Play Store initially — Google's review process adds friction and the app handles Bitcoin which triggers extra scrutiny.

**Consequences**: Users must enable "Install from unknown sources" for direct APK. F-Droid provides reproducible builds. Zapstore reaches the Bitcoin/Nostr user base directly.

---

## Implementation Phases

### Phase 1: Rust Core — Bitaxe Discovery Module (estimated effort: 1 week)

**Goal**: Extend `ehash-mobile-core` with Bitaxe discovery types and Translator SV1 address resolution.

**Tasks**:
- [ ] Add `bitaxe` module to `ehash-mobile-core` with types: `BitaxeDevice { hostname, ip, port, model, hashrate, firmware_version }`
- [ ] Add `TranslatorInfo { node_id, sv1_host, sv1_port }` type to represent a discovered Translator
- [ ] Implement Iroh mDNS Translator discovery in Rust (reuse `iroh-mdns-address-lookup` crate already in workspace)
- [ ] Expose via UniFFI: `discover_translator(timeout_ms: u32) -> Option<TranslatorInfo>`
- [ ] Expose via UniFFI: `get_translator_sv1_address(node_id: String) -> Result<(String, u16)>` (queries Translator RPC for its SV1 listen address)
- [ ] Add `ConfigureRequest { stratum_url, stratum_port, stratum_user, stratum_password, hostname }` type for Bitaxe configuration

**Dependencies**: `ehash-iroh` crate (already exists), `iroh-mdns-address-lookup` (already in workspace)

**Validation**: Unit test: mock Translator Iroh endpoint → mobile-core discovers it via NodeId → retrieves SV1 address.

**Wiki grounding**: Based on [Iroh Unified Connectivity spec](spec-iroh-unified-connectivity-2026-06-07.md) which defines EhashTranslatorService with GetConfig RPC.

---

### Phase 2: Android App Shell + Bitaxe Discovery UI (estimated effort: 2 weeks)

**Goal**: Jetpack Compose app that discovers Bitaxes on the LAN and displays them.

**Tasks**:
- [ ] Android project scaffold: Gradle + Kotlin + Compose + Material 3
- [ ] Integrate Rust AAR (cargo-ndk cross-compile for arm64-v8a, armeabi-v7a, x86_64)
- [ ] Implement NSD scanner: `NsdManager.discoverServices("_http._tcp.", NsdManager.PROTOCOL_DNS_SD, listener)`
- [ ] Filter discovered services: HTTP probe `GET /api/system/info` on each → parse JSON for Bitaxe identification (look for `ASICModel`, `boardVersion`, `hashRate` fields)
- [ ] Manual IP entry: text field + probe button → same HTTP identification flow
- [ ] Device list UI: card per Bitaxe showing hostname, model, hashrate, firmware version, current pool configuration
- [ ] Pull-to-refresh re-scan
- [ ] Handle permissions: `ACCESS_WIFI_STATE`, `CHANGE_WIFI_MULTICAST_STATE` (for mDNS)

**Dependencies**: None beyond standard Android SDK

**Validation**: App discovers a real Bitaxe on the same WiFi network, displays its info.

**Wiki grounding**: Based on [tranche-configuration-mobile-patterns](../wiki/concepts/tranche-configuration-mobile-patterns.md) for card-based device listing UX.

---

### Phase 3: Translator Connection + Bitaxe Auto-Configuration (estimated effort: 1.5 weeks)

**Goal**: App finds the Translator, then configures each Bitaxe to mine through it.

**Tasks**:
- [ ] Translator discovery screen: "Searching for ehash Translator on your network..."
  - Iroh mDNS discovery (via UniFFI call to Rust core)
  - 10-second timeout → show "Not found — Scan QR code" button
  - QR scanner (CameraX + ML Kit barcode) parsing `ehash://connect?ticket=...&pair=...`
- [ ] After Translator found: query its SV1 address via EhashTranslatorService.GetConfig RPC
- [ ] Onboarding: generate or import hpub (key generation via ehash-mobile-core)
- [ ] Auto-configure flow for each Bitaxe:
  - `PATCH /api/system/settings` with JSON body:
    ```json
    {
      "stratumURL": "192.168.1.X",
      "stratumPort": 3333,
      "stratumUser": "hpub1q08...c57.bitaxe-gamma-01",
      "stratumPassword": "x"
    }
    ```
  - Show progress indicator per device
  - Verify configuration took effect: re-read `/api/system/info` after restart
- [ ] "Configure All" batch button + individual device configure buttons
- [ ] Handle Bitaxe restart (AxeOS restarts automatically on settings change — poll until device responds again, ~5-10 seconds)

**Dependencies**: Phase 1 (Translator discovery types), Phase 2 (device list UI)

**Validation**: Bitaxe connects to Translator, shares begin flowing, visible in Translator logs.

**Wiki grounding**: Based on [spec-ehash-protocol](spec-ehash-protocol-2026-06-21.md) §2.3 username format: `hpub1...suffix.worker_name`.

---

### Phase 4: Daemon Pairing + Mining Dashboard (estimated effort: 1.5 weeks)

**Goal**: Full Iroh pairing with the ehash daemon (JDC), real-time mining status display.

**Tasks**:
- [ ] Implement QR pairing flow (from ADR-3): scan → connect via NodeTicket → send PairRequest → receive PairAck
- [ ] Store paired daemon info persistently (DataStore/EncryptedSharedPreferences)
- [ ] Dashboard screen:
  - Mining status: hashrate (aggregate across all paired Bitaxes), shares submitted/accepted, uptime
  - Per-device breakdown (worker suffix → device correlation)
  - Connection status indicator (green/amber/red)
- [ ] Streaming mining status via Iroh RPC (EhashJdcService.GetMiningStatus)
- [ ] Pull daemon log stream (StreamLogs RPC) — filterable log viewer
- [ ] Auto-reconnect on connection loss (exponential backoff)

**Dependencies**: Phase 3 (Translator connection establishes Iroh infrastructure)

**Validation**: Dashboard shows live hashrate matching Bitaxe's actual output.

**Wiki grounding**: Based on [Iroh Unified Connectivity spec](spec-iroh-unified-connectivity-2026-06-07.md) §API: EhashJdcService.GetMiningStatus, StreamLogs.

---

### Phase 5: Full Wallet — Token Balance, Lifecycle, Melt (estimated effort: 2 weeks)

**Goal**: Complete ehash wallet matching the mobile ADR scope.

**Tasks**:
- [ ] Token balance display: grouped by difficulty tranche (Iron/Bronze/Silver/Gold)
  - Per-tranche: token count, estimated sat value, keyset state badge
  - Total estimated value in sats + fiat equivalent
- [ ] Keyset lifecycle visualization:
  - Active → Calculating → Melting → Expired state machine
  - Progress indicators for each keyset
  - Push notifications on state transitions (via Iroh token_notifications stream)
- [ ] Melt flow:
  - Select tokens (by keyset or "melt all ready")
  - Enter Lightning destination (BOLT11 invoice paste or BOLT12 offer)
  - Execute melt via daemon proxy (MeltQuoteRequest → MeltExecuteRequest)
  - Success/failure display with payment preimage
- [ ] Auto-melt toggle: when keysets enter Melting state, automatically melt to a pre-configured BOLT12 offer
- [ ] Token receive notifications (TokenEvent stream from daemon)
- [ ] NUT-13 deterministic secret backup (mnemonic display for wallet recovery)

**Dependencies**: Phase 4 (daemon connection for wallet proxying)

**Validation**: Tokens arrive after shares submitted → display in wallet → melt to Lightning invoice succeeds.

**Wiki grounding**: Based on [mobile ADR](adr-ehash-mobile-app-2026-06-06.md) ADR-4 (CDK wallet + lifecycle tracker) and [plan-forge-full-wallet](plan-forge-full-wallet-2026-06-17.md) (wallet logic reuse via ehash-cli library).

---

### Phase 6: Polish, Testing, Distribution (estimated effort: 1.5 weeks)

**Goal**: Production-ready APK with proper error handling and distribution pipeline.

**Tasks**:
- [ ] Error states:
  - Bitaxe unreachable (WiFi changed, device off)
  - Translator disconnected (Iroh reconnection with exponential backoff)
  - Daemon unreachable (show last-known state, queue operations)
- [ ] Offline resilience: cached token balance, queued melt requests
- [ ] Settings screen:
  - Paired devices list (with "unpair" option)
  - Auto-melt destination configuration
  - Worker name template for auto-config
  - Theme (dark/light, Material You dynamic colors)
- [ ] Build pipeline:
  - GitHub Actions: cargo-ndk cross-compile → AAR → Gradle assembleRelease
  - APK signing (release keystore)
  - Reproducible builds for F-Droid
- [ ] Distribution:
  - GitHub Releases (signed APK)
  - F-Droid metadata (fdroiddata recipe)
  - Zapstore listing (Nostr kind:32267 app metadata)
- [ ] Integration test: full pipeline on regtest (ehash-dev stack + mock Bitaxe HTTP server)

**Dependencies**: All prior phases

**Validation**: Fresh install on a new phone → discover Bitaxe → find Translator → configure → mining → tokens arrive → melt succeeds. End-to-end in under 3 minutes.

---

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| AxeOS API changes between firmware versions | No versioned API contract | Probe `/api/system/info` for version field; maintain compatibility matrix; degrade gracefully |
| Android NSD flaky on some OEMs | Known Android fragmentation issue | mDNS timeout → automatic fallback to manual IP; clear user messaging |
| Iroh binary size bloats APK | Iroh + CDK + LDK in Rust core | LTO + panic=abort + opt-level=z + strip; target ~8-12MB per ABI; split APK per architecture |
| Bitaxe on different VLAN than phone | Common in enterprise/mesh networks | Manual IP entry covers this; clear error: "Bitaxe must be on the same WiFi network" |
| AxeOS CORS blocks non-local requests | ESP-Miner validates private IP ranges | App makes requests from same LAN (private IP) — always passes CORS. If somehow blocked, note that mobile HTTP clients don't enforce CORS (browser-only) |
| UniFFI async↔Kotlin suspend edge cases | [Mobile ADR](adr-ehash-mobile-app-2026-06-06.md) risk table | Pin UniFFI version; proven by BDK-RN and cdk-kotlin |
| User's phone on mobile data, not WiFi | Discovery requires LAN | Show clear "Connect to WiFi" prompt; detect network type before scanning |

## Open Questions

- Should the app also configure the Bitaxe's WiFi (for first-time hardware setup where the Bitaxe is in AP mode)?
- Should SV2 direct mining be offered as an option if the Bitaxe firmware supports it (ESP-Miner has `stratum_protocol` field)?
- Should the app support Bitaxe Swarm (multi-device firmware feature) natively, or treat each device independently?
- How should the app handle multiple Translators on the same network (multi-operator household)?
- Should the app offer ASIC tuning (frequency/voltage) through the AxeOS API, or keep that in the native AxeOS web UI?

## Sources Consulted

- [ADR: e# Mobile App](adr-ehash-mobile-app-2026-06-06.md) — Full architecture: Kotlin/Compose + UniFFI + Iroh + CDK wallet + QR pairing
- [Spec: Iroh Unified Connectivity](spec-iroh-unified-connectivity-2026-06-07.md) — irpc services, mDNS discovery, ALPN routing, mobile UniFFI
- [Spec: ehash Protocol](spec-ehash-protocol-2026-06-21.md) — Identity system (hpub + worker suffix), Translator role, SV2 flow
- [Plan: Forge Full Wallet](plan-forge-full-wallet-2026-06-17.md) — Wallet logic reuse path via ehash-cli library
- [Tranche Difficulty Band Calibration](../wiki/concepts/tranche-difficulty-band-calibration.md) — Bitaxe hardware profiles, Iron tranche assignment
- [Tranche Config Mobile Patterns](../wiki/concepts/tranche-configuration-mobile-patterns.md) — Touch-optimized card UX patterns
- [Remote Connectivity Options](../wiki/concepts/remote-connectivity-options.md) — Iroh mDNS discovery, DaemonController trait
- [ehash-mobile-core crate](../../crates/ehash-mobile-core/) — Existing Rust mobile library (DaemonConnection, pairing, wallet)
- [Iroh mDNS discovery](../../forks/sv2-apps/stratum-apps/src/network_helpers/iroh/discovery.rs) — Production mDNS implementation
- [Bitaxe Gamma board support](../../forks/mujina/mujina-miner/src/board/bitaxe_gamma.md) — Hardware specs, firmware requirements
- [ESP-Miner/AxeOS HTTP API](https://github.com/skot/ESP-Miner) — REST endpoints: PATCH /api/system/settings, GET /api/system/info
- [Android NsdManager](https://developer.android.com/develop/connectivity/wifi/use-nsd) — mDNS service discovery API (API 16+)
