---
title: "Spec: Iroh Unified Connectivity for ehash"
type: spec
format: spec
sources:
  - wiki/concepts/remote-connectivity-options.md
  - wiki/concepts/gui-reconnection-architecture.md
  - wiki/concepts/multi-slot-orchestration.md
  - output/plan-iroh-transport-ehash-2026-06-02.md
  - output/spec-sv2-apps-fork-rewrite-2026-06-04.md
  - output/adr-ehash-mobile-app-2026-06-06.md
generated: 2026-06-07
---

# Spec: Iroh Unified Connectivity for ehash

> Generated from [e# repo wiki](.wiki/_index.md) (13 articles consulted)

## Executive Summary

A unified Iroh connectivity layer that enables all ehash components — JDC, Translator, Mint, Hashboard (desktop GUI), and mobile — to discover, authenticate, and communicate over NAT-traversing P2P connections. Each daemon embeds its own `iroh::Endpoint` with a unique Ed25519 identity (NodeId). Clients connect directly to each service's NodeId. The RPC layer uses irpc (typed, Postcard-serialized) for all Rust-to-Rust communication; mobile uses UniFFI to call the Rust client directly. Web is a future consideration (WebTransport/WASM path deferred).

---

## System Architecture

### Component Topology

```
                    ┌─────────────────────────────────────────┐
                    │           Relay Network                   │
                    │  (encrypted passthrough, no plaintext)    │
                    └────┬──────────┬──────────┬──────────┬────┘
                         │          │          │          │
                    ┌────▼───┐ ┌────▼───┐ ┌────▼───┐ ┌───▼────┐
                    │Hashboard│ │ Mobile │ │  CLI   │ │ Web*   │
                    │(desktop)│ │(phone) │ │        │ │(future)│
                    └────┬───┘ └────┬───┘ └───┬────┘ └────────┘
                         │          │          │
        Direct multi-service connections (by NodeId):
                         │          │          │
    ┌────────────────────┼──────────┼──────────┼─────────────────┐
    │                    ▼          ▼          ▼                  │
    │  ┌──────────┐  ┌──────────┐  ┌──────────┐  ┌──────────┐   │
    │  │ bitcoind │  │ehash-jdc │  │ehash-mint│  │translator│   │
    │  │ (no iroh)│  │ NodeId B │  │ NodeId C │  │ NodeId D │   │
    │  └──────────┘  └─────┬────┘  └────┬─────┘  └─────┬────┘   │
    │                       │            │              │         │
    │                       └────────────┼──────────────┘         │
    │                     SV2 messages   │  SV2 messages          │
    │                     (TCP or Iroh)  │  (TCP or Iroh)         │
    │                                                             │
    │                     Mining Host                              │
    └─────────────────────────────────────────────────────────────┘
```

### Design Principles

1. **Embedded endpoints** — Each daemon binds its own `iroh::Endpoint` (2 UDP sockets + TLS state per service; negligible on mining hardware)
2. **Direct multi-service** — Clients connect to each service's NodeId independently (no gateway proxy)
3. **Transport-agnostic SV2** — Same Noise NX messages flow over TCP or Iroh QUIC streams
4. **irpc for RPC** — Compile-time typed services with Postcard serialization for all Rust communication
5. **UniFFI for mobile** — Kotlin/Swift call Rust irpc client directly (no JSON serialization layer)
6. **Feature-gated** — All iroh code behind `#[cfg(feature = "iroh-transport")]`

### Per-Service Endpoint Responsibilities

| Service | NodeId | Accepts From | Provides |
|---------|--------|-------------|----------|
| ehash-jdc | B | Translator (SV2), Hashboard (RPC), Mobile (RPC) | Mining status, share metrics, config |
| ehash-mint | C | JDC (SV2), Hashboard (RPC), Mobile (RPC) | Wallet ops, keyset lifecycle, melt |
| translator | D | Miner (SV2), JDC (SV2) | SV1→SV2 translation, upstream relay |

bitcoind does NOT embed Iroh — it's always local or over SSH/RPC.

---

## API Design

### irpc Service Definitions

#### EhashJdcService (on ehash-jdc)

```rust
use irpc::rpc_requests;
use serde::{Serialize, Deserialize};

#[rpc_requests(EhashJdcService)]
enum JdcRequest {
    // Status & monitoring
    #[rpc(response = MiningStatus)]
    GetMiningStatus,

    #[rpc(response = ServiceHealth)]
    HealthCheck,

    // Configuration
    #[rpc(response = JdcConfig)]
    GetConfig,

    #[rpc(response = ())]
    UpdateConfig(JdcConfigUpdate),

    // Log streaming (server-streaming)
    #[server_streaming(item = LogLine)]
    StreamLogs(LogFilter),

    // Share metrics
    #[rpc(response = ShareStats)]
    GetShareStats,

    // Pairing (mobile onboarding)
    #[rpc(response = PairAck)]
    Pair(PairRequest),
}
```

#### EhashMintService (on ehash-mint)

```rust
#[rpc_requests(EhashMintService)]
enum MintRequest {
    // Wallet operations
    #[rpc(response = TokenBalance)]
    GetBalance,

    #[rpc(response = Vec<KeysetStateInfo>)]
    GetKeysetStates,

    #[rpc(response = MeltQuoteResponse)]
    CreateMeltQuote(MeltQuoteRequest),

    #[rpc(response = MeltResult)]
    ExecuteMelt(MeltExecuteRequest),

    // Token streaming (server-streaming)
    #[server_streaming(item = TokenEvent)]
    StreamTokens,

    // Keyset lifecycle notifications
    #[server_streaming(item = KeysetStateChange)]
    StreamKeysetChanges,

    // Status
    #[rpc(response = MintStatus)]
    GetStatus,

    #[rpc(response = ServiceHealth)]
    HealthCheck,

    // Log streaming
    #[server_streaming(item = LogLine)]
    StreamLogs(LogFilter),

    // Pairing
    #[rpc(response = PairAck)]
    Pair(PairRequest),
}
```

#### EhashTranslatorService (on translator)

```rust
#[rpc_requests(EhashTranslatorService)]
enum TranslatorRequest {
    #[rpc(response = TranslatorStatus)]
    GetStatus,

    #[rpc(response = ServiceHealth)]
    HealthCheck,

    #[rpc(response = TranslatorConfig)]
    GetConfig,

    #[rpc(response = ())]
    UpdateConfig(TranslatorConfigUpdate),

    #[server_streaming(item = LogLine)]
    StreamLogs(LogFilter),
}
```

### Shared Data Types

```rust
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MiningStatus {
    pub is_mining: bool,
    pub hashrate_hps: f64,
    pub shares_submitted: u64,
    pub shares_accepted: u64,
    pub uptime_secs: u64,
    pub upstream: Option<String>,
    pub mode: MiningMode,
    pub active_channels: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum MiningMode { Pool, Solo }

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TokenBalance {
    pub total_ehash: u64,
    pub tranches: Vec<TrancheBalance>,
    pub estimated_sats: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TrancheBalance {
    pub tranche_index: usize,
    pub ehash: u64,
    pub keyset_id: String,
    pub keyset_state: KeysetState,
    pub estimated_sats: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum KeysetState {
    Active,
    Calculating { started_at_height: u64 },
    Melting { ehash_to_sat_ratio: f64, expires_at_height: u64 },
    Expired,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TokenEvent {
    pub ehash_amount: u64,
    pub keyset_id: String,
    pub tranche_index: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct KeysetStateChange {
    pub keyset_id: String,
    pub old_state: KeysetState,
    pub new_state: KeysetState,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ServiceHealth {
    pub service: String,
    pub healthy: bool,
    pub uptime_secs: u64,
    pub version: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LogLine {
    pub timestamp: i64,
    pub level: LogLevel,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum LogLevel { Trace, Debug, Info, Warn, Error }

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct LogFilter {
    pub level: Option<LogLevel>,
    pub contains: Option<String>,
    pub last_n: Option<usize>,
}

// Pairing (mobile/Hashboard onboarding)
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PairRequest {
    pub pair_token: String,      // 32-byte hex, single-use, 10min expiry
    pub client_node_id: String,  // Caller's Iroh NodeId
    pub hpub: Option<String>,    // Mining identity (mobile only)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PairAck {
    pub daemon_name: String,
    pub node_id: String,
    pub version: String,
    pub status: ServiceHealth,
}

// Melt operations
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MeltQuoteRequest {
    pub keyset_id: String,
    pub amount: u64,
    pub bolt11: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MeltQuoteResponse {
    pub quote_id: String,
    pub amount: u64,
    pub fee_reserve: u64,
    pub expiry: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MeltExecuteRequest {
    pub quote_id: String,
    pub proofs: Vec<ProofForMelt>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProofForMelt {
    pub keyset_id: String,
    pub amount: u64,
    pub secret: String,
    pub c: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MeltResult {
    pub state: String, // "paid", "pending", "failed"
    pub sat_amount: u64,
    pub payment_preimage: Option<String>,
}
```

---

## Data Model

### Identity & Key Storage

Each daemon generates and persists an Ed25519 keypair on first run:

```
~/.ehash-jdc/
├── iroh.key            # Ed25519 secret key (0600 perms)
├── iroh.node_id        # Derived NodeId (public, printed at startup)
└── admission.json      # Allowlist of client NodeIds

~/.ehash-mint/
├── iroh.key
├── iroh.node_id
└── admission.json

~/.ehash-translator/
├── iroh.key
├── iroh.node_id
└── admission.json
```

### Admission Policy

```rust
#[derive(Serialize, Deserialize)]
pub struct AdmissionPolicy {
    pub mode: AdmissionMode,
    pub allowed_node_ids: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub enum AdmissionMode {
    /// Accept only listed NodeIds (production default)
    Allowlist,
    /// Accept any connection (dev/testing)
    Open,
    /// Require valid pair token for first connection, then allowlist
    PairThenAllowlist,
}
```

### Connection Profiles (Hashboard config)

```json
{
  "connections": [
    {
      "name": "Home Miner",
      "services": {
        "jdc": { "node_id": "abc123...", "relay_url": null },
        "mint": { "node_id": "def456...", "relay_url": null },
        "translator": { "node_id": "ghi789...", "relay_url": null }
      },
      "paired_at": "2026-06-07T12:00:00Z"
    }
  ]
}
```

### ALPN Protocol Identifiers

```rust
pub const ALPN_EHASH_RPC_V1: &[u8] = b"/ehash/rpc/1";
pub const ALPN_EHASH_SV2_V1: &[u8] = b"/ehash/sv2/1";
```

---

## Implementation Details

### Endpoint Lifecycle (per daemon)

```rust
use iroh::{Endpoint, SecretKey, NodeId};
use irpc::Router;

pub struct IrohEndpoint {
    endpoint: Endpoint,
    node_id: NodeId,
    admission: AdmissionPolicy,
}

impl IrohEndpoint {
    pub async fn bind(config_dir: &Path, admission: AdmissionPolicy) -> Result<Self> {
        let key = load_or_generate_key(config_dir)?;
        let endpoint = Endpoint::builder()
            .secret_key(key.clone())
            .alpns(vec![
                ALPN_EHASH_RPC_V1.to_vec(),
                ALPN_EHASH_SV2_V1.to_vec(),
            ])
            .bind()
            .await?;

        let node_id = key.public();
        tracing::info!(%node_id, "Iroh endpoint bound");

        // Write NodeId to file for easy discovery
        let node_id_path = config_dir.join("iroh.node_id");
        std::fs::write(&node_id_path, node_id.to_string())?;

        Ok(Self { endpoint, node_id, admission })
    }

    pub async fn accept_loop<S: irpc::Service>(self, router: Router<S>) {
        while let Some(incoming) = self.endpoint.accept().await {
            let conn = match incoming.await {
                Ok(c) => c,
                Err(e) => { tracing::warn!("Accept error: {e}"); continue; }
            };

            // Check admission
            let peer_id = conn.remote_node_id();
            if !self.admission.allows(&peer_id) {
                tracing::warn!(%peer_id, "Rejected: not in allowlist");
                conn.close(1u32.into(), b"not authorized");
                continue;
            }

            let alpn = conn.alpn();
            match alpn.as_slice() {
                ALPN_EHASH_RPC_V1 => {
                    let r = router.clone();
                    tokio::spawn(async move { r.accept(conn).await });
                }
                ALPN_EHASH_SV2_V1 => {
                    // Hand off to SV2 Noise handler (existing code path)
                    tokio::spawn(handle_sv2_over_iroh(conn));
                }
                _ => {
                    tracing::warn!(?alpn, "Unknown ALPN, closing");
                    conn.close(2u32.into(), b"unknown protocol");
                }
            }
        }
    }
}

fn load_or_generate_key(config_dir: &Path) -> Result<SecretKey> {
    let key_path = config_dir.join("iroh.key");
    if key_path.exists() {
        let bytes = std::fs::read(&key_path)?;
        Ok(SecretKey::try_from_bytes(&bytes)?)
    } else {
        let key = SecretKey::generate();
        // Atomic write with restrictive perms
        let tmp = tempfile::NamedTempFile::new_in(config_dir)?;
        std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o600))?;
        std::fs::write(tmp.path(), key.to_bytes())?;
        tmp.persist(&key_path)?;
        Ok(key)
    }
}
```

### Client Connection (Hashboard/Mobile)

```rust
use iroh::{Endpoint, NodeId, NodeTicket};
use irpc::Client;

pub struct IrohClient {
    endpoint: Endpoint,
}

impl IrohClient {
    pub async fn new() -> Result<Self> {
        let endpoint = Endpoint::builder().bind().await?;
        Ok(Self { endpoint })
    }

    pub async fn connect_jdc(&self, node_id: NodeId) -> Result<Client<EhashJdcService>> {
        let conn = self.endpoint
            .connect(node_id, ALPN_EHASH_RPC_V1)
            .await?;
        Ok(Client::new(conn))
    }

    pub async fn connect_mint(&self, node_id: NodeId) -> Result<Client<EhashMintService>> {
        let conn = self.endpoint
            .connect(node_id, ALPN_EHASH_RPC_V1)
            .await?;
        Ok(Client::new(conn))
    }

    pub async fn connect_from_ticket(
        &self,
        ticket: NodeTicket,
    ) -> Result<iroh::Connection> {
        let node_id = ticket.node_id();
        // Ticket includes relay hints for initial connection
        self.endpoint.add_node_addr(ticket.node_addr().clone())?;
        self.endpoint.connect(node_id, ALPN_EHASH_RPC_V1).await
    }
}
```

### SV2 over Iroh (Mining Transport)

```rust
/// Wraps an iroh bidirectional QUIC stream as AsyncRead + AsyncWrite
/// for the existing Noise NX handshake code.
pub struct IrohDuplex {
    send: iroh::stream::SendStream,
    recv: iroh::stream::RecvStream,
}

impl AsyncRead for IrohDuplex { /* delegate to recv */ }
impl AsyncWrite for IrohDuplex { /* delegate to send */ }

/// After ALPN negotiation selects SV2, run the standard Noise handshake
/// over the QUIC stream just as over TCP.
async fn handle_sv2_over_iroh(conn: iroh::Connection) {
    let (send, recv) = conn.open_bi().await.unwrap();
    let duplex = IrohDuplex { send, recv };

    // Same code path as TCP — NoiseGenericStream<IrohDuplex>
    let noise_stream = NoiseGenericStream::new(duplex, noise_config).await;
    // ... process SV2 messages as normal
}
```

### Mobile Integration (UniFFI)

```rust
// Exposed via uniffi::export
#[uniffi::export]
impl EhashMobileClient {
    pub async fn connect(&self, node_ticket: String) -> Result<(), MobileError> {
        let ticket: NodeTicket = node_ticket.parse()?;
        self.iroh_client.connect_from_ticket(ticket).await?;
        Ok(())
    }

    pub async fn pair(&self, pair_token: String) -> Result<PairAck, MobileError> {
        let req = PairRequest {
            pair_token,
            client_node_id: self.my_node_id().to_string(),
            hpub: Some(self.hpub.clone()),
        };
        // RPC call via irpc client
        self.jdc_client.pair(req).await.map_err(Into::into)
    }

    pub async fn get_mining_status(&self) -> Result<MiningStatus, MobileError> {
        self.jdc_client.get_mining_status().await.map_err(Into::into)
    }

    pub async fn get_balance(&self) -> Result<TokenBalance, MobileError> {
        self.mint_client.get_balance().await.map_err(Into::into)
    }

    pub async fn stream_tokens(&self, callback: Box<dyn TokenCallback>) -> Result<(), MobileError> {
        let mut stream = self.mint_client.stream_tokens().await?;
        while let Some(event) = stream.next().await {
            callback.on_token(event);
        }
        Ok(())
    }
}
```

### QR Onboarding Flow

```
1. Daemon generates:     pair_token = random_bytes(32).hex()
                         node_ticket = endpoint.node_ticket(relay_hints)
                         qr_payload = "ehash://connect?ticket={ticket}&pair={token}"
                         
2. Display QR on:        Hashboard UI, CLI stdout, or physical label

3. Mobile scans QR →     Parse ConnectPayload { node_ticket, pair_token }

4. Mobile connects →     endpoint.connect(ticket.node_id, ALPN_RPC_V1)

5. Mobile sends Pair →   PairRequest { pair_token, client_node_id, hpub }

6. Daemon validates →    token matches & not expired (10min TTL)
                         Add client_node_id to admission allowlist
                         Persist allowlist to admission.json

7. Daemon responds →     PairAck { daemon_name, node_id, version, status }

8. Future connections →  Client connects by stored NodeId
                         Daemon checks allowlist (no token needed)
```

---

## Configuration

### Daemon Config (TOML)

```toml
# ehash-mint.toml
[iroh]
enabled = true
secret_key_path = "~/.ehash-mint/iroh.key"
# Optional: restrict discovery
discovery_dht = true
discovery_local = true     # mDNS for LAN
relay_url = "https://relay.iroh.network"

[iroh.admission]
mode = "pair_then_allowlist"    # "open" | "allowlist" | "pair_then_allowlist"
allowed_node_ids = []           # auto-populated after pairing

# ehash-jdc.toml
[iroh]
enabled = true
secret_key_path = "~/.ehash-jdc/iroh.key"
discovery_dht = true
discovery_local = true

[iroh.admission]
mode = "pair_then_allowlist"
allowed_node_ids = []

# translator.toml
[iroh]
enabled = true
prefer_transport = "iroh"  # "tcp" | "iroh" | "both"
upstream_node_id = "abc123..."  # JDC's NodeId for upstream SV2
```

### Hashboard Config (JSON)

```json
{
  "slots": [{
    "name": "Home Miner",
    "transport": {
      "type": "iroh",
      "services": {
        "jdc": { "node_id": "...", "relay_url": null },
        "mint": { "node_id": "...", "relay_url": null }
      }
    }
  }]
}
```

---

## Security Model

### Dual-Layer Encryption

| Layer | Protocol | Identity | Purpose |
|-------|----------|----------|---------|
| Transport | Iroh QUIC (TLS 1.3) | Ed25519 NodeId | Admission control, NAT traversal |
| Application | SV2 Noise NX | secp256k1 AuthorityKey | Protocol authentication (mining only) |

For RPC connections (Hashboard/mobile → daemons), only the Iroh layer applies. For SV2 mining connections (JDC↔Translator↔Mint), both layers apply (double encryption, intentional — different trust models).

### Key Hierarchy

```
Per-service keys:
  ~/.ehash-mint/iroh.key     → NodeId C (Ed25519, transport identity)
  ~/.ehash-mint/noise.key    → AuthorityKey (secp256k1, SV2 protocol auth)

Per-client keys:
  ~/.config/hashboard/iroh.key  → NodeId X (Hashboard's identity)
  Phone app storage/iroh.key    → NodeId Y (Mobile's identity)
```

### Threat Model

| Threat | Mitigation |
|--------|------------|
| Relay sees traffic | QUIC encryption — relay is encrypted passthrough only |
| Unknown client connects | Admission allowlist (PairThenAllowlist mode) |
| Stolen pair token | 10-minute expiry, single-use, bound to NodeId on first use |
| Key compromise | Rotate: generate new key, update admission lists on peers |
| NodeId spoofing | Ed25519 signatures in QUIC handshake — cryptographically impossible |

---

## Testing Strategy

### Unit Tests

- `iroh.key` generation, persistence, atomic write
- Admission policy: allowlist accept/reject, pair token validation/expiry
- ALPN routing (RPC vs SV2 connections)
- QR payload parsing/serialization roundtrip
- Config deserialization (TOML iroh sections)

### Integration Tests

- **SV2 over Iroh**: ShareReport, BlockFoundReport, MintConnectionSetup flow end-to-end over Iroh transport (same message types as TCP path)
- **RPC service**: Client connects → Pair → GetMiningStatus → StreamLogs
- **Multi-service**: Client connects to both JDC and Mint independently, operations work in parallel
- **Admission rejection**: Unpaired NodeId cannot call any RPC method
- **Reconnection**: Kill client, reconnect → streaming resumes

### E2E Tests (ehash-dev environment)

- Full mining stack with `--features iroh-transport`:
  - Translator ↔ JDC over Iroh (SV2 shares flow)
  - JDC ↔ Mint over Iroh (share reports reach mint)
  - Hashboard connects to all services via NodeId
  - Mobile simulator pairs via QR, receives token stream
- **NAT simulation**: Run relay in docker, verify hole-punching fallback

---

## Deployment

### Feature Flag Rollout

```toml
# Cargo.toml for each daemon
[features]
default = []
iroh-transport = ["dep:iroh", "dep:irpc"]
```

Phase 1: Build and test with `--features iroh-transport`
Phase 2: Enable by default once stable (`default = ["iroh-transport"]`)
Phase 3: Remove TCP-only codepaths (breaking change, major version)

### Migration Path

1. **Additive**: Iroh endpoints are opt-in via `[iroh] enabled = true`
2. **Dual-stack**: Daemons accept BOTH TCP and Iroh connections simultaneously
3. **No breaking changes**: Existing TCP deployments continue working unchanged
4. **Gradual migration**: Operators enable Iroh per-service at their own pace

### Crate Structure

```
crates/ehash-iroh/          # New shared crate
├── src/
│   ├── lib.rs              # Re-exports
│   ├── endpoint.rs         # IrohEndpoint (bind, accept_loop)
│   ├── client.rs           # IrohClient (connect, connect_from_ticket)
│   ├── admission.rs        # AdmissionPolicy, pair token validation
│   ├── identity.rs         # Key generation, persistence
│   ├── config.rs           # TOML config schema
│   ├── alpn.rs             # Protocol identifiers
│   ├── duplex.rs           # IrohDuplex (AsyncRead/AsyncWrite wrapper)
│   └── services/
│       ├── mod.rs
│       ├── jdc.rs          # EhashJdcService definition
│       ├── mint.rs         # EhashMintService definition
│       └── translator.rs   # EhashTranslatorService definition
└── Cargo.toml
```

This shared crate is depended on by `ehash-jdc`, `ehash-mint`, `ehash-translator`, `hashboard`, and `ehash-mobile-core`.

---

## Open Questions

- Should Iroh NodeId be derivable from the existing Noise authority key (single secret) or independent?
- Key rotation procedure: how do paired clients learn a new NodeId after rotation?
- Should `ehash-dev` default to Iroh or TCP for local development?
- CI environments: will BitTorrent DHT discovery work behind restrictive NAT?
- Rate limiting on the RPC layer: should we limit StreamLogs throughput to prevent client overwhelm?

---

## Sources Consulted

- [remote-connectivity-options](wiki/concepts/remote-connectivity-options.md) — Iroh architecture decisions, DaemonController trait, per-service endpoints
- [gui-reconnection-architecture](wiki/concepts/gui-reconnection-architecture.md) — Iroh connection = liveness proof, no PID checking
- [plan-iroh-transport-ehash-2026-06-02](output/plan-iroh-transport-ehash-2026-06-02.md) — 6-phase integration plan, feature gating
- [spec-sv2-apps-fork-rewrite-2026-06-04](output/spec-sv2-apps-fork-rewrite-2026-06-04.md) — Feature 8: Sv2Connector/Sv2Listener traits, IrohDuplex, NoiseGenericStream
- [adr-ehash-mobile-app-2026-06-06](output/adr-ehash-mobile-app-2026-06-06.md) — Mobile QR pairing, token streaming, UniFFI architecture
- [multi-slot-orchestration](wiki/concepts/multi-slot-orchestration.md) — per-slot transport selection
- [json-state-persistence](wiki/concepts/json-state-persistence.md) — NodeId storage patterns
- `ehash-mobile-protocol/src/lib.rs` — Request/Response/PushEvent typed envelopes
- `ehash-mobile-core/src/daemon.rs` — DaemonConnection stub (will become IrohClient)
- `ehash-gui/src/transport/ssh.rs` — SSH pattern replicated for Iroh
- `ehash-gui/src/transport/mod.rs` — DaemonController trait definition
- [raw/2026-06-02-iroh-endpoint-embedding-vs-agent](raw/articles/2026-06-02-iroh-endpoint-embedding-vs-agent.md) — Embedded decision rationale
- [raw/2026-06-02-iroh-p2p-networking-for-remote-control](raw/articles/2026-06-02-iroh-p2p-networking-for-remote-control.md) — NAT traversal, relay, irpc framework
