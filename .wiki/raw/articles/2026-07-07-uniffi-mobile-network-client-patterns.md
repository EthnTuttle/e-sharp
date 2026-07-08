---
title: "UniFFI Mobile Network Client Patterns: Async, Streaming, Binary Size"
source: synthesis (mozilla uniffi-rs docs, BDK-FFI source, LDK-Node bindings, johnthagen/min-sized-rust)
type: article
tags: [uniffi, rust, android, kotlin, async, streaming, binary-size, ffi, bdk, ldk-node]
ingested: 2026-07-07
confidence: high
summary: "Best practices for Rust+UniFFI Android integration for network device management: async fn→suspend fun mapping, streaming via poll-based or callback patterns, domain-specific error enums, binary size optimization (LTO, panic=abort, strip, feature gating), and critical Android mDNS constraint (MulticastLock required before Rust mDNS works)."
---

# UniFFI Mobile Network Client Patterns

## 1. Async: tokio → Kotlin Suspend

UniFFI 0.28+ with `features = ["tokio"]` directly maps `async fn` to Kotlin `suspend fun`. The mechanism:
- Each async export generates 4 scaffolding functions: handle creator, `rust_future_poll`, `rust_future_complete`, `rust_future_free`
- Runtime-agnostic polling: Kotlin coroutines drive the poll loop; no separate Rust event loop thread needed
- `#[uniffi::export]` on `async fn` is sufficient (no UDL annotation needed)

## 2. Streaming Data (watch channels → Flow)

UniFFI has no built-in streaming primitive. Established patterns:

### Pattern A: Poll-Based (LDK-Node)
```rust
#[uniffi::export]
impl Node {
    pub async fn next_event_async(&self) -> Event { ... }
    pub fn event_handled(&self) { ... }
}
```
Kotlin:
```kotlin
val events = flow {
    while (true) { emit(node.nextEventAsync()) }
}
```

### Pattern B: Callback Interface (Observer)
```rust
#[uniffi::export(with_foreign)]
pub trait MiningStatusListener: Send + Sync {
    fn on_status_update(&self, status: MiningStatus);
    fn on_error(&self, error: String);
}
```
Kotlin implements the trait, passes to Rust. Rust spawns a tokio task that calls the methods.
Constraint: all parameters by value (no references).

### Pattern C: Hybrid (Recommended)
- Poll-based for infrequent events (keyset state transitions)
- Callback for high-frequency data (hashrate updates, telemetry)

### Cancellation
No native UniFFI cancellation support. Implement via:
- Separate `cancel()` method
- `Arc<AtomicBool>` checked in polling loops
- Drop the object to trigger shutdown

## 3. Network Client: Rust vs Kotlin Decision

### Keep in Rust:
- Iroh P2P connections (no Kotlin binding exists)
- CGMiner socket protocol (shares logic with desktop)
- Any protocol where desktop + mobile share code
- Crypto operations (already uses CDK)

### Consider Kotlin-native (OkHttp):
- Simple REST calls to LAN devices (AxeOS HTTP)
- Android-specific networking (VPN awareness, battery saver)
- Avoids pulling reqwest into .so (~1MB)

### Multi-Protocol Miner Client Decision:
| Protocol | Recommendation | Rationale |
|----------|---------------|-----------|
| Iroh RPC | Rust (required) | No Kotlin SDK |
| Bitaxe REST | Kotlin (existing) | Simple HTTP, already implemented |
| CGMiner TCP | Rust (via asic-rs) | Custom protocol, shared with desktop |
| Whatsminer AES | Rust (via asic-rs) | Crypto required, shared with desktop |
| Braiins gRPC | Rust (via asic-rs) | Complex protocol, shared |
| Mujina HTTP | Kotlin or via Iroh tunnel | Simple REST, LAN-only |

## 4. Critical: Android mDNS Constraint (MulticastLock)

**Android WiFi radios drop multicast packets by default for power saving.** The Rust `iroh-mdns-address-lookup` crate uses a pure-Rust mDNS implementation that WILL NOT receive mDNS responses without a MulticastLock.

### Required:
```xml
<!-- AndroidManifest.xml -->
<uses-permission android:name="android.permission.CHANGE_WIFI_MULTICAST_STATE" />
```

### Kotlin wrapper pattern:
```kotlin
val wifiManager = getSystemService(WIFI_SERVICE) as WifiManager
val multicastLock = wifiManager.createMulticastLock("miner_discovery")

suspend fun discoverTranslator(timeoutMs: Int): TranslatorInfo? {
    multicastLock.acquire()
    return try {
        EhashMobileCore.discoverTranslator(timeoutMs)  // UniFFI call
    } finally {
        multicastLock.release()
    }
}
```

### Important: MulticastLock is Java/Kotlin-only API — cannot be acquired from native Rust code.

## 5. Binary Size Optimization

### Release profile for mobile .so:
```toml
[profile.release-mobile]
inherits = "release"
opt-level = "z"       # Size over speed
lto = true            # Cross-crate dead code elimination
codegen-units = 1     # Max optimization opportunity
panic = "abort"       # Remove unwinding (~10% savings)
strip = true          # Remove symbols (30%+ savings)
```

### Impact ranking:
1. **strip = true**: 30%+ reduction (removes debug symbols)
2. **LTO + codegen-units = 1**: 10-20% (dead code elimination)
3. **panic = "abort"**: 5-10% (removes unwinding machinery)
4. **opt-level = "z"**: Variable (trades speed for size)
5. **Feature flags**: Disable unused protocol support

### For multi-protocol miner client:
- Gate protocols with features: `features = ["cgminer", "http-rest", "iroh-p2p"]`
- Use `reqwest` minimal: `default-features = false, features = ["json", "rustls-tls"]`
- Or use `ureq` (much smaller) for simple HTTP from Rust
- Profile with `cargo-bloat --release --crates` to find what dominates

### asic-rs binary size consideration:
- Supports ~10 miner types — check if it has feature flags to exclude unused ones
- If not feature-gated: all protocol implementations included regardless of usage
- May need to vendor/fork for mobile use with selective compilation

## 6. Error Handling Across FFI

### BDK-FFI pattern: many small error enums
```rust
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum DiscoveryError {
    #[error("timeout after {timeout_ms}ms")]
    Timeout { timeout_ms: u64 },
    
    #[error("no WiFi connection")]
    NoWifi,
    
    #[error("multicast not available")]
    MulticastUnavailable,
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum MinerConfigError {
    #[error("miner at {ip} unreachable")]
    Unreachable { ip: String },
    
    #[error("authentication failed")]
    AuthFailed,
    
    #[error("invalid parameter: {detail}")]
    InvalidParam { detail: String },
}
```

In Kotlin, these become sealed exception subclasses:
```kotlin
try { configurePool(miner, pool) }
catch (e: MinerConfigError.Unreachable) { showError("Can't reach ${e.ip}") }
catch (e: MinerConfigError.AuthFailed) { showPasswordDialog() }
```

### Key rules:
- Error types must be enums (not structs)
- Never expose internal crate errors directly across FFI
- Map at the boundary with explicit From impls
- Async errors work identically (Result<T, E> from async fn throws in Kotlin)
- Each function should throw only its relevant error type (not one giant enum)
