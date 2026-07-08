---
title: "Playbook: Integrating asic-rs into Mobile App for Multi-Miner LAN Management"
type: playbook
format: implementation-guide
sources:
  - wiki/concepts/asic-rs-mobile-integration-architecture.md
  - wiki/output/plan-android-bitaxe-companion-2026-06-30.md
  - wiki/output/adr-ehash-mobile-app-2026-06-06.md
  - raw/articles/2026-07-07-asic-rs-crate-multi-miner-management.md
  - raw/articles/2026-07-07-miner-remote-configuration-apis-landscape.md
  - raw/articles/2026-07-07-miner-lan-discovery-and-mobile-fleet-management.md
  - raw/articles/2026-07-07-uniffi-mobile-network-client-patterns.md
generated: 2026-07-07
---

# Playbook: Integrating asic-rs into Mobile App for Multi-Miner LAN Management

> The original question: "integrating asic-rs into mobile app to configure other miners on the same network"

## Answer Summary

**asic-rs** (crates.io, v0.7.2, 256 Foundation) is the right crate for this. It provides an async Rust `Box<dyn Miner>` abstraction that speaks CGMiner/btminerRPC/AxeOS/Braiins protocols to Antminer, Whatsminer, Avalon, Bitaxe, NerdAxe, and firmware variants. Add it to `ehash-mobile-core`, expose key operations via UniFFI, and the phone becomes a universal miner fleet controller.

The main integration challenges are:
1. **Discovery** — traditional ASICs don't advertise via mDNS; need subnet scanning
2. **Binary size** — asic-rs supports many protocols; may need feature-gating
3. **MulticastLock** — Android drops multicast packets; Kotlin must acquire lock before Rust mDNS works
4. **Mujina connectivity** — currently localhost-only; needs Iroh embed or `0.0.0.0` bind

---

## Implementation Steps

### Step 1: Add asic-rs to ehash-mobile-core

```toml
# crates/ehash-mobile-core/Cargo.toml
[dependencies]
asic-rs = { version = "0.7", default-features = false }
# Check available features — ideally gate per-manufacturer support:
# features = ["antminer", "whatsminer", "bitaxe", "braiins"]
```

Verify feature flags exist by checking the crate's Cargo.toml. If asic-rs doesn't have granular features, consider whether the binary size is acceptable or if you need to fork.

### Step 2: Create `miner.rs` Module in ehash-mobile-core

```rust
// crates/ehash-mobile-core/src/miner.rs

use serde::{Deserialize, Serialize};
use crate::error::MinerError;

/// Detected miner type from probing
#[derive(Debug, Clone, uniffi::Enum)]
pub enum MinerType {
    Antminer,
    Whatsminer,
    Avalon,
    Bitaxe,
    NerdAxe,
    BraiinsOs,
    Vnish,
    Mujina,
    Unknown,
}

/// Unified miner telemetry exposed to Kotlin
#[derive(Debug, Clone, uniffi::Record)]
pub struct MinerInfo {
    pub ip: String,
    pub miner_type: MinerType,
    pub model: String,
    pub hashrate_gh: f64,
    pub temperature_c: f64,
    pub fan_speed_pct: u8,
    pub power_watts: Option<f64>,
    pub firmware: String,
    pub pools: Vec<PoolInfo>,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PoolInfo {
    pub url: String,
    pub user: String,
    pub active: bool,
}

/// Probe a miner at the given IP to identify its type and retrieve telemetry.
#[uniffi::export]
pub async fn probe_miner(ip: String) -> Result<MinerInfo, MinerError> {
    // Use asic-rs MinerFactory to detect and query
    let miner = asic_rs::detect(&ip).await
        .map_err(|e| MinerError::Unreachable { ip: ip.clone(), detail: e.to_string() })?;
    let data = miner.get_data().await
        .map_err(|e| MinerError::QueryFailed { detail: e.to_string() })?;
    Ok(map_miner_data(data, &ip))
}

/// Configure pool settings on a remote miner.
#[uniffi::export]
pub async fn configure_miner_pool(
    ip: String,
    pool_url: String,
    pool_user: String,
    pool_password: String,
) -> Result<(), MinerError> {
    let miner = asic_rs::detect(&ip).await
        .map_err(|e| MinerError::Unreachable { ip: ip.clone(), detail: e.to_string() })?;
    // Build pool config per asic-rs API
    miner.set_pools(/* PoolGroupConfig */).await
        .map_err(|e| MinerError::ConfigFailed { detail: e.to_string() })?;
    Ok(())
}

/// Restart a miner.
#[uniffi::export]
pub async fn restart_miner(ip: String) -> Result<(), MinerError> {
    let miner = asic_rs::detect(&ip).await
        .map_err(|e| MinerError::Unreachable { ip: ip.clone(), detail: e.to_string() })?;
    miner.restart().await
        .map_err(|e| MinerError::ConfigFailed { detail: e.to_string() })?;
    Ok(())
}

/// LED identify (blink) a miner for physical location.
#[uniffi::export]
pub async fn identify_miner(ip: String) -> Result<(), MinerError> {
    let miner = asic_rs::detect(&ip).await
        .map_err(|e| MinerError::Unreachable { ip: ip.clone(), detail: e.to_string() })?;
    miner.identify().await
        .map_err(|e| MinerError::ConfigFailed { detail: e.to_string() })?;
    Ok(())
}
```

### Step 3: Add Domain-Specific Error Type

```rust
// In crates/ehash-mobile-core/src/error.rs (extend or new file)

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum MinerError {
    #[error("miner at {ip} unreachable: {detail}")]
    Unreachable { ip: String, detail: String },

    #[error("authentication failed for miner at {ip}")]
    AuthFailed { ip: String },

    #[error("query failed: {detail}")]
    QueryFailed { detail: String },

    #[error("configuration failed: {detail}")]
    ConfigFailed { detail: String },

    #[error("unsupported operation for this miner type")]
    Unsupported,
}
```

### Step 4: Subnet Scanner in Kotlin

```kotlin
// mobile/android/app/src/main/kotlin/com/pioneerhash/ehash/discovery/SubnetScanner.kt

class SubnetScanner(
    private val wifiNetworkProvider: WifiNetworkProvider,
    private val scope: CoroutineScope,
) {
    private val _miners = MutableStateFlow<List<MinerInfo>>(emptyList())
    val miners: StateFlow<List<MinerInfo>> = _miners.asStateFlow()

    suspend fun scanSubnet() {
        val localIp = wifiNetworkProvider.getLocalIpAddress() ?: return
        val subnet = localIp.substringBeforeLast(".")

        // Parallel probe ports 80 + 4028 on all 254 hosts
        val jobs = (1..254).map { host ->
            scope.async(Dispatchers.IO) {
                val ip = "$subnet.$host"
                // Quick TCP connect test first (100ms timeout)
                if (isPortOpen(ip, 4028, 100) || isPortOpen(ip, 80, 100)) {
                    try {
                        // Use Rust/UniFFI to probe via asic-rs
                        EhashMobileCore.probeMiner(ip)
                    } catch (e: Exception) { null }
                } else null
            }
        }
        val results = jobs.awaitAll().filterNotNull()
        _miners.value = results
    }

    private fun isPortOpen(ip: String, port: Int, timeoutMs: Int): Boolean {
        return try {
            val socket = wifiNetworkProvider.getSocketFactory()?.createSocket()
                ?: java.net.Socket()
            socket.connect(java.net.InetSocketAddress(ip, port), timeoutMs)
            socket.close()
            true
        } catch (e: Exception) { false }
    }
}
```

### Step 5: MulticastLock for Iroh mDNS

Add to the discovery flow in Kotlin:

```kotlin
// In BitaxeDiscoveryService or a new IrohDiscoveryService

private val multicastLock: WifiManager.MulticastLock by lazy {
    val wifiManager = context.getSystemService(Context.WIFI_SERVICE) as WifiManager
    wifiManager.createMulticastLock("ehash_iroh_discovery")
}

suspend fun discoverTranslator(timeoutMs: Int): TranslatorInfo? {
    multicastLock.acquire()
    return try {
        EhashMobileCore.discoverTranslator(timeoutMs.toUInt())
    } finally {
        if (multicastLock.isHeld) multicastLock.release()
    }
}
```

Add permission if not already present:
```xml
<uses-permission android:name="android.permission.CHANGE_WIFI_MULTICAST_STATE" />
```

### Step 6: Mujina Iroh Embed (Optional — Deep Integration)

To make mujina discoverable via Iroh (same pattern as Translator):

1. Add `ehash-iroh` as dependency to mujina-miner
2. In `daemon.rs`, bind an IrohEndpoint alongside the HTTP server
3. Accept RPC connections that proxy to the local HTTP API
4. Phone discovers mujina via Iroh mDNS, gets identity-based connection

This is a larger change to mujina and can be deferred. The simpler path:
- Set `MUJINA_API_LISTEN=0.0.0.0:7785`
- Add mDNS advertisement (e.g., via `mdns-sd` crate advertising `_mujina._tcp`)
- Phone discovers via NSD alongside Bitaxes
- Or: manual IP entry → asic-rs probe (if asic-rs adds mujina backend)

### Step 7: UI — Device List Extension

Extend `DeviceListScreen.kt` to show both BitaxeDevice cards and MinerDevice cards:

```kotlin
// In DeviceList composable
items(uiState.bitaxeDevices, key = { "bitaxe-${it.ip}" }) { device ->
    DeviceCard(device = device)
}
items(uiState.minerDevices, key = { "miner-${it.ip}" }) { miner ->
    MinerCard(miner = miner) // New composable for asic-rs miners
}
```

The MinerCard shows: model, type badge (Antminer/Whatsminer/etc.), hashrate, temperature, pool, with action buttons for Configure/Restart/Identify.

---

## Architecture Decision: Where Each Protocol Lives

| Protocol | Implementation | Exposed Via |
|----------|---------------|-------------|
| Iroh RPC (Translator/JDC/Mint) | Rust (`ehash-iroh`) | UniFFI |
| Bitaxe AxeOS HTTP | Kotlin (`BitaxeApiClient`) | Direct |
| CGMiner TCP (Antminer) | Rust (`asic-rs`) | UniFFI |
| btminerRPC + AES (Whatsminer) | Rust (`asic-rs`) | UniFFI |
| Braiins gRPC | Rust (`asic-rs`) | UniFFI |
| Mujina HTTP | Kotlin (same pattern as Bitaxe) OR Iroh tunnel | Direct or UniFFI |
| Subnet TCP scanning | Kotlin (Android socket) | Direct |
| mDNS discovery (Bitaxe) | Kotlin (NsdManager) | Direct |
| mDNS discovery (Iroh) | Rust (iroh-mdns) | UniFFI (with MulticastLock wrapper) |

---

## Binary Size Budget

Estimate for arm64 .so with current + asic-rs:

| Component | Estimated Size |
|-----------|---------------|
| ehash-iroh + iroh | ~4-5 MB |
| CDK (Cashu) | ~2-3 MB |
| asic-rs (all backends) | ~2-4 MB (estimate) |
| asic-rs (2-3 backends) | ~1-2 MB (with features) |
| UniFFI scaffolding | ~0.5 MB |
| **Total .so** | **~10-14 MB** |

With `strip = true` + `lto = true` + `panic = "abort"`: expect 30-40% reduction → **~7-9 MB final**.

Acceptable for a modern Android app (Play Store average app size is 40-80 MB).

---

## Testing Strategy

1. **Unit tests** (Rust): Mock asic-rs responses, verify UniFFI type mapping
2. **Integration tests**: Run against real Bitaxe on LAN (already have hardware)
3. **Mock miner server**: Create a simple TCP server mimicking CGMiner responses for Antminer testing without hardware
4. **E2E on regtest**: Full flow: discover → probe → configure pool → verify shares arriving

---

## Resolved Questions (Gap-Closing Research)

### 1. asic-rs Feature Flags — YES, Granular Per-Backend

asic-rs has **15 individual feature flags**, one per firmware backend:

```toml
[dependencies]
asic-rs = { version = "0.7", default-features = false, features = ["core", "antminer", "whatsminer", "bitaxe"] }
```

Available features: `antminer`, `whatsminer`, `bitaxe`, `braiins`, `avalonminer`, `nerdaxe`, `vnish`, `epic`, `luxminer`, `marathon`, `futurebit`, `auradine`, `proto`, `sealminer`, `volcminer`.

**Key finding**: "Makes" crates (hardware model definitions) are always compiled, but firmware *implementations* (the actual API communication code) are gated by features. Braiins uses HTTP/JSON — NOT gRPC/protobuf — so no tonic/prost overhead.

### 2. asic-rs Does NOT Support Mujina (Yet)

- Zero references to "mujina" in asic-rs code, issues, or PRs
- No scanner probe on port 7785
- Adding a mujina backend would be straightforward (bitaxe backend is the template — both are simple HTTP/JSON)
- The "Proto" backend talks to Proto Rig (chassis controller on port 80), which is separate from mujina (board-level firmware on port 7785)
- **Blocker**: mujina binds to localhost by default — asic-rs can't reach it without `MUJINA_API_LISTEN=0.0.0.0:7785` or Iroh tunnel

**Recommendation**: For now, skip asic-rs for mujina. Use either:
- Iroh tunnel (identity-based, E2E encrypted, NAT-traversing) — preferred for deep ehash integration
- Direct Kotlin HTTP client to port 7785 (if mujina is on same LAN and binds to 0.0.0.0)
- Later: contribute a mujina backend upstream to asic-rs

### 3. Binary Size Impact — Modest (+0.7-1.0 MB production)

Confirmed via dependency tree analysis against the actual built .so:

| Configuration | Marginal .so increase (strip+LTO) |
|---------------|-----------------------------------|
| All 15 backends | +1.0-1.5 MB |
| 4 backends (antminer, whatsminer, bitaxe, braiins) | **+0.7-1.0 MB** |
| 2 backends (antminer, whatsminer only) | +0.6-0.8 MB |

**Why so small**: 159 of 309 asic-rs deps are already in ehash-mobile-core's tree (tokio, reqwest, rustls, serde, ring, futures). No gRPC. No duplicate TLS stack. Marginal additions: regex (full), chrono, flate2, diqwest (digest auth), md5crypt.

**Production .so projection**: ~10-11 MB total (from ~9-10 MB without asic-rs). APK download: ~4.5-5.5 MB compressed.

### 4. Keep Kotlin `BitaxeApiClient` — Don't Migrate to asic-rs

**Decision**: Keep the Kotlin client for Bitaxe.

Rationale:
- Already working, tested, simple (3 endpoints)
- Zero FFI overhead for quick LAN reads
- OkHttp respects Android networking (VPN bypass via WifiNetworkProvider already implemented)
- asic-rs adds no value here since AxeOS is trivial HTTP/JSON
- Binary size is saved by not enabling asic-rs `bitaxe` feature (though cost is minimal)

Use asic-rs only for miners needing complex protocols: Antminer (CGMiner socket + digest auth), Whatsminer (AES-encrypted btminerRPC), Braiins (multi-endpoint HTTP).

### 5. Subnet Scanning — User-Triggered Only

**Decision**: Subnet scan on explicit user action, NOT automatic.

Rationale:
- Scanning 254 hosts × 2 ports = 508 connection attempts
- Battery impact: ~5-15 seconds of active WiFi radio
- Background scanning would drain battery and generate network traffic
- mDNS (Tier 1 + 2) runs passively and catches Bitaxe + Iroh devices
- Add a "Scan for more miners" button that triggers Tier 3 subnet scan
- Show results incrementally as probes succeed (don't wait for all 254 to finish)

### 6. Whatsminer Authentication UX

**Default password**: `admin` (factory default on all Whatsminer models).

**Protocol**: btminerRPC uses `get_token` → md5_crypt(password, salt) → SHA256 → AES-256-ECB encryption. Token expires after 30 minutes. asic-rs handles all this internally — the app just passes the password string.

**Read-only mode (no auth needed)**: `summary`, `pools`, `devs`, `devdetails`, `get_miner_info`, `get_psu_info` all work without authentication. Password is only needed for write commands (`update_pools`, `reboot`, `set_power_mode`, `set_target_freq`).

**Wrong password error**: `{"STATUS":"E","Code":-1,"Msg":"Decrypt failed"}` — app shows "Incorrect password" dialog.

**Two-tier storage model** (fleet default + per-device override):

```kotlin
// Extend existing DaemonStore pattern (EncryptedSharedPreferences)
const val PREFS_FILE = "ehash_miner_credentials"
const val KEY_FLEET_PASSWORD = "fleet_whatsminer_password"  // Default: "admin"
fun deviceKey(ip: String) = "device_password_$ip"           // Per-device override
```

**UX flow**:
1. Monitoring: no auth needed (read-only commands work without password)
2. On first write operation (e.g., "Configure Pools"):
   - Try fleet default password (pre-set to `admin`)
   - If succeeds → proceed
   - If `Decrypt failed` → show password dialog pre-filled with fleet default
   - On success with new password + "Remember" checked → store per-device
3. Settings screen: "Fleet Whatsminer Password" field (one password for all)
4. Device detail: "Use fleet default" toggle + per-device override field

**Storage**: `EncryptedSharedPreferences` (AES-256-GCM, Android Keystore master key). Already proven in existing `DaemonStore.kt`.

### 7. AxeOS Swarm Mode — Don't Integrate, Build Better

**Finding**: AxeOS "Swarm mode" is purely a browser-side UI — NOT a firmware coordination protocol.

- No swarm API exists on the device
- No device-to-device communication
- The browser page just polls each device's standard REST API individually
- Device lists persist in browser `localStorage` only

**Decision**: The mobile app ignores Swarm mode entirely and implements its own fleet management:
- **Batch pool configuration**: PATCH `/api/system` to N devices in parallel
- **Batch actions**: restart/pause/resume across all devices
- **Device grouping**: Use `swarmColor` field from `/api/system/asic` for visual family badges
- **Persistent device list**: Store discovered devices in local DB (Room/DataStore)

This is architecturally superior to Swarm because it has persistent state, works offline, and supports batch operations.

---

## Cargo.toml Addition (Ready to Use)

```toml
# In crates/ehash-mobile-core/Cargo.toml [dependencies]
asic-rs = { version = "0.7", default-features = false, features = ["core", "antminer", "whatsminer", "braiins"] }
```

Note: `bitaxe` feature omitted since Kotlin handles Bitaxe directly. Add it if you want to unify all miner management in Rust.

---

## Release Profile (Add to Workspace Cargo.toml)

```toml
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```
