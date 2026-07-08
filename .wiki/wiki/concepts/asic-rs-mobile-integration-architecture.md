---
title: "asic-rs Mobile Integration Architecture"
type: concept
tags: [asic-rs, mobile, android, miner-management, uniffi, discovery, multi-protocol, fleet-management]
created: 2026-07-07
updated: 2026-07-07
confidence: high
sources:
  - 2026-07-07-asic-rs-crate-multi-miner-management
  - 2026-07-07-miner-remote-configuration-apis-landscape
  - 2026-07-07-miner-lan-discovery-and-mobile-fleet-management
  - 2026-07-07-uniffi-mobile-network-client-patterns
summary: "Architecture for integrating the asic-rs crate into the ehash mobile app to discover and configure heterogeneous miners on the local network. Three-tier discovery (Iroh mDNS, Android NSD, subnet scan) + unified control via asic-rs Box<dyn Miner> trait + Kotlin UI layer."
---

# asic-rs Mobile Integration Architecture

> Extend the ehash mobile app from Bitaxe-only management to a universal miner fleet controller using the `asic-rs` crate for multi-manufacturer protocol abstraction.

## Problem Statement

The ehash mobile app currently manages only Bitaxe devices (via AxeOS HTTP API) and connects to the ehash Translator via Iroh. A home miner's network likely also contains:
- Mujina-powered devices (custom USB-attached boards with Axum API)
- Antminers (CGMiner API on port 4028)
- Whatsminers (encrypted btminerRPC on port 4028)
- Braiins OS devices (gRPC on port 50051)

Each speaks a different protocol. Without abstraction, the mobile app would need separate implementations for each.

## Solution: asic-rs as Protocol Abstraction Layer

`asic-rs` (crates.io, v0.7.2, 256 Foundation) provides:
- **`Box<dyn Miner>`** polymorphic trait: unified interface across all hardware
- **`MinerFactory`**: given an IP, probes and auto-detects manufacturer/firmware
- **Supported backends**: Antminer, Whatsminer, Avalon, Bitaxe, NerdAxe + Braiins/Vnish/LuxOS/EPic/Marathon/HiveOS firmware
- **Operations**: pool management, fan control, frequency/power tuning, restart, LED locate, pause/resume
- **Async/tokio native**: matches `ehash-mobile-core` runtime

Same 256 Foundation org that produces Mujina — complementary, not competing.

## Architecture: Three-Tier Discovery + Unified Control

```
┌─────────────────────────────────────────────────────────────┐
│                    ehash Android App (Kotlin/Compose)         │
├─────────────────────────────────────────────────────────────┤
│  UI Layer: DeviceListScreen → DeviceDetailScreen             │
│  ├── BitaxeDevice cards (existing)                           │
│  ├── MinerDevice cards (new — any miner type)               │
│  └── TranslatorCard + DaemonCard (existing)                  │
├─────────────────────────────────────────────────────────────┤
│  Discovery Layer (Kotlin)                                    │
│  ├── BitaxeDiscoveryService (Android NSD, existing)          │
│  ├── IrohDiscovery (UniFFI→Rust, existing for Translator)   │
│  └── SubnetScanner (new — TCP probe ports 80+4028)          │
├─────────────────────────────────────────────────────────────┤
│  Control Layer (Rust via UniFFI)                             │
│  ├── ehash-mobile-core (existing: Iroh, CDK wallet)          │
│  └── asic-rs (new: MinerFactory→Box<dyn Miner>)             │
│      ├── CGMiner TCP socket (Antminer)                       │
│      ├── btminerRPC + AES (Whatsminer)                       │
│      ├── AxeOS HTTP (Bitaxe — overlaps Kotlin client)        │
│      ├── gRPC/Protobuf (Braiins OS+)                         │
│      └── Mujina HTTP (if added as backend)                   │
├─────────────────────────────────────────────────────────────┤
│  Transport Layer                                             │
│  ├── Iroh QUIC (NAT-traversing, E2E encrypted)              │
│  ├── LAN HTTP/TCP (direct to device, unencrypted)            │
│  └── WiFi-bound socket factory (VPN bypass)                  │
└─────────────────────────────────────────────────────────────┘
```

## Discovery Strategy

### Tier 1: Iroh mDNS (ehash ecosystem — instant, passive)
- Discovers: Translator, JDC, Mint, potentially Mujina (if Iroh-embedded)
- Mechanism: `iroh-mdns-address-lookup` subscribes to `_irohv1._udp.local`
- Auth: Mutual Ed25519
- NAT-traversing: Yes (relay fallback)
- **Critical Android note**: Requires `MulticastLock` acquired in Kotlin before Rust mDNS works

### Tier 2: Android NSD (Bitaxe — fast, 2-5s)
- Discovers: Bitaxe/AxeOS (`_http._tcp`), potentially Braiins (`bosminer.local`)
- Mechanism: `NsdManager.discoverServices()` + HTTP probe
- Auth: None (LAN only)
- Already implemented in `BitaxeDiscoveryService.kt`

### Tier 3: Subnet Scan (traditional ASICs — slow, 5-15s, user-triggered)
- Discovers: Antminer, Whatsminer, any HTTP/CGMiner-exposing device
- Mechanism: Parallel TCP connect on ports 80 + 4028 across /24
- Identification: asic-rs `MinerFactory` probes to detect type
- Auth: Device-specific (IP ACL, password, AES token)
- Triggered explicitly ("Scan for more miners" button)

### Tier 4: Manual Entry (always available)
- User enters IP address
- asic-rs probes to identify miner type
- Falls through to direct Mujina HTTP if no asic-rs match

## Integration Paths

### Option A: asic-rs in Rust Core (Recommended)

Add `asic-rs` as dependency of `ehash-mobile-core`:

```toml
[dependencies]
asic-rs = { version = "0.7", default-features = false, features = ["antminer", "whatsminer", "bitaxe"] }
```

Expose via UniFFI:
```rust
#[uniffi::export]
pub async fn probe_miner(ip: String) -> Result<MinerInfo, DiscoveryError> {
    let miner = asic_rs::MinerFactory::probe(&ip).await?;
    let data = miner.get_data().await?;
    Ok(MinerInfo::from(data))
}

#[uniffi::export]
pub async fn configure_pool(ip: String, url: String, user: String, pass: String) -> Result<(), MinerConfigError> {
    let miner = asic_rs::MinerFactory::probe(&ip).await?;
    miner.set_pools(PoolGroupConfig { ... }).await?;
    Ok(())
}
```

**Pros:**
- Unified protocol handling in one place
- Desktop (egui) and mobile share exact same miner control code
- asic-rs already handles all protocol quirks (AES encryption, etc.)

**Cons:**
- Binary size impact (multiple protocol implementations)
- May overlap with existing Kotlin `BitaxeApiClient`
- Need to check asic-rs feature flag granularity

### Option B: Hybrid (asic-rs for complex protocols, Kotlin for simple HTTP)

Keep `BitaxeApiClient.kt` for Bitaxe (simple REST, already working).
Use asic-rs only for miners needing complex protocols:
- CGMiner socket (Antminer)
- AES-encrypted btminerRPC (Whatsminer)
- gRPC (Braiins)

**Pros:**
- Minimal binary size increase (only complex protocol support)
- Existing Bitaxe flow unchanged
- Progressive adoption

**Cons:**
- Two code paths for Bitaxe (Kotlin direct + asic-rs)
- Less code sharing with desktop

### Option C: Iroh Tunnel to Mujina (for mujina-specific deep integration)

Embed Iroh endpoint in mujina-miner → phone discovers via Iroh mDNS → Iroh QUIC tunnel to mujina HTTP API.

Already has precedent: `iroh-tunnel` binary in `crates/ehash-iroh/src/bin/`.

**Pros:**
- Full NAT traversal, E2E encryption, mutual auth
- Consistent with existing Translator/JDC connectivity
- mujina gets the same "discover by identity" UX as other daemons

**Cons:**
- Requires changes to mujina-miner (Iroh dependency)
- Only solves mujina, not Antminer/Whatsminer
- Iroh adds complexity if mujina is always on same LAN

## Recommended Path: Option A + C

1. **Add asic-rs** to `ehash-mobile-core` for universal miner control (pools, fan, freq)
2. **Embed Iroh** in mujina for deep ehash integration (identity, mutual auth, NAT traversal)
3. **Keep Kotlin BitaxeApiClient** for quick Bitaxe monitoring (low-latency, no FFI overhead for simple GET)
4. **Add SubnetScanner** in Kotlin for Tier 3 discovery (port 4028 probing)

## Data Model Extension

```kotlin
// Existing
data class BitaxeDevice(hostname, ip, port, model, hashrate, ...)

// New — wraps asic-rs MinerData
data class MinerDevice(
    val ip: String,
    val minerType: MinerType,  // ANTMINER, WHATSMINER, AVALON, BRAIINS, MUJINA
    val model: String,
    val hashrate: Double,
    val temperature: Double,
    val fanSpeed: Int,
    val pools: List<PoolInfo>,
    val power: Double?,
    val firmware: String,
)

enum class MinerType { BITAXE, ANTMINER, WHATSMINER, AVALON, BRAIINS, MUJINA, UNKNOWN }
```

## Binary Size (Confirmed Modest)

asic-rs has **granular feature flags** per firmware backend. With targeted features:

```toml
asic-rs = { version = "0.7", default-features = false, features = ["core", "antminer", "whatsminer", "braiins"] }
```

**Measured marginal cost**: +0.7-1.0 MB (production build with strip+LTO+panic=abort).

Why so small: 159 of 309 asic-rs deps overlap with existing ehash-mobile-core tree (tokio, reqwest, rustls, serde). No gRPC/protobuf (Braiins uses HTTP). No duplicate TLS stack.

**Production .so**: ~10-11 MB total. APK download: ~4.5-5.5 MB compressed. Acceptable.

## Security & Auth

- CGMiner API: IP ACL only — phone must be on same LAN segment
- Whatsminer: AES-256-CBC, key derived from admin password (default: `admin`). Read-only commands (summary, pools) work without auth. Store credentials in `EncryptedSharedPreferences`.
- Braiins: JWT token from username/password login
- AxeOS/Mujina: No auth — relies on network isolation
- **None of these are safe over the internet** — LAN-only assumption
- For remote access: use Iroh tunnel (E2E encrypted, mutual auth)

## Mujina Integration Note

asic-rs does NOT have a mujina backend. Mujina is localhost-only by default (port 7785). Options:
1. **Iroh embed** in mujina (preferred for ehash ecosystem) — phone discovers via Iroh mDNS
2. **Bind to 0.0.0.0** + mDNS advertise — simplest for LAN-only use
3. **Contribute mujina backend** to asic-rs upstream (bitaxe backend is template)

## See Also

- [[remote-connectivity-options]] — SSH vs Iroh for daemon control
- [[tranche-configuration-mobile-patterns]] — touch UX patterns
- [[plan-android-bitaxe-companion-2026-06-30]] — full app roadmap
- [[adr-ehash-mobile-app-2026-06-06]] — architecture decisions
