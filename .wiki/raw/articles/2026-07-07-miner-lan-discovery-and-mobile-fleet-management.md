---
title: "Miner LAN Discovery Protocols & Mobile Fleet Management Landscape"
source: synthesis (Android NsdManager docs, iroh-mdns-address-lookup source, Foreman/HiveOS/AwesomeMiner docs, ESP-Miner mDNS, Home Assistant fleet integration)
type: article
tags: [mdns, nsd, discovery, mobile, fleet-management, hive-os, foreman, bitaxe, iroh, lan-scanning]
ingested: 2026-07-07
confidence: high
summary: "Discovery protocols for finding miners on LAN (mDNS, Iroh mDNS, subnet scan, DHCP fingerprinting) and landscape of mobile fleet management tools (Hive OS cloud-agent, Awesome Miner relay, Foreman Pickaxe, AxeOS Fleet Manager, Home Assistant integration). Key finding: no Rust-based mobile-native LAN-only multi-miner management tool exists."
---

# Miner LAN Discovery Protocols & Mobile Fleet Management

## Part 1: Discovery Protocols

### 1. mDNS (Bonjour/Avahi) — Best for Bitaxe

**Which miners advertise via mDNS:**
- Bitaxe/AxeOS: `_http._tcp` + `_axeos._sub._http._tcp` (hostname.local, port 80)
- Braiins OS+: `bosminer.local` (mDNS hostname, no service type)
- Antminer/Whatsminer/Avalon: No mDNS

**AxeOS mDNS details:**
- Service type: `_http._tcp`
- Subtype: `_axeos._sub._http._tcp` (for targeted discovery)
- TXT records: board version, firmware version, ASIC model
- Hostname: configurable (default: `bitaxe`)
- Conflict resolution: appends MAC suffix on hostname collision

**Android NsdManager (API 16+):**
```kotlin
nsdManager.discoverServices("_http._tcp.", NsdManager.PROTOCOL_DNS_SD, listener)
```
- Required permissions: `ACCESS_WIFI_STATE`, `CHANGE_WIFI_MULTICAST_STATE`
- Android 12+: still works but requires multicast permission explicitly

### 2. Iroh mDNS — Best for ehash Ecosystem

**Protocol details** (from `iroh-mdns-address-lookup` crate):
- Service name: `_irohv1._udp.local` (configurable)
- Record format: `{base32_endpoint_id}._irohv1._udp.local`
- TXT attributes: `relay` (URL), `user-data` (arbitrary)
- EndpointId: base32-encoded Ed25519 public key (lowercase, no padding)
- Events: `Discovered { endpoint_info, last_updated }`, `Expired { endpoint_id }`

**ehash discovery pattern:**
1. Phone creates ephemeral Iroh endpoint (N0 preset with mDNS)
2. Subscribes to discovery events
3. For each discovered peer, probes via bi-stream: sends command, parses response
4. Distinguishes Translator from JDC/Mint by response type
5. 3-second per-peer probe timeout, configurable overall timeout

**Advantages over plain mDNS:**
- Mutual crypto auth (Ed25519)
- NAT traversal (hole punching + relay fallback)
- Can discover across VLANs if relay is configured
- Encrypted transport (QUIC)
- Identity-based addressing (survives IP changes)

### 3. Subnet Scan + Port Probe — Fallback for Traditional ASICs

**Target ports:**
| Port | Service | Miners |
|------|---------|--------|
| 80 | HTTP Web UI | All (Antminer, Whatsminer, Avalon, Bitaxe) |
| 443 | HTTPS | Some Antminer S19+, Vnish |
| 4028 | CGMiner/BFGMiner RPC | Antminer (older), Whatsminer |
| 8080 | Alternate HTTP | Some Whatsminer |
| 7785 | Mujina API | Mujina instances |
| 50051 | Braiins gRPC | Braiins OS+ |

**Mobile considerations:**
- Full /24 scan (254 hosts × 6 ports) = ~1524 connection attempts
- Parallel probing (50-100 concurrent): 5-15 seconds for /24
- Android 10+: ARP cache restricted, cannot read `/proc/net/arp`
- Better approach: scan port 80 + 4028 only (covers 95% of miners)

**Identification after probe:**
- Port 80 HTTP: parse response headers/body to identify firmware
- Port 4028: send `{"command":"version"}`, parse response for CGMiner/BMMiner/btminer
- Whatsminer: `{"cmd":"get_token"}` distinguishes from Antminer

### 4. DHCP Hostname — Informational Only

- Antminers usually register hostname "Antminer" in DHCP
- Bitaxes register their configured hostname
- Not programmatically accessible from mobile without router API access
- Unreliable for automated discovery

### 5. Whatsminer UDP Broadcast (Port 14235)

Some Whatsminer models support `DeviceFind` UDP broadcast:
- Client broadcasts on port 14235
- Miners respond with basic identification
- Not documented publicly, limited firmware support

## Part 2: Mobile Fleet Management Landscape

### Commercial (Cloud-Dependent)

| Tool | Architecture | Mobile | Multi-Miner | LAN-Only |
|------|-------------|--------|-------------|----------|
| Hive OS | Agent firmware → cloud API → mobile app | iOS/Android | Yes (broad) | No |
| Foreman/OBM | "Pickaxe" LAN agent → cloud SaaS → web | Responsive web | Yes (enterprise) | No |
| Braiins Farm Monitor | BOS firmware → cloud dashboard | Responsive web | BOS-only | No |
| Awesome Miner | Windows hub → cloud relay → mobile | Android app | Yes (broad) | Partially |

### Self-Hosted (LAN-Only)

| Tool | Language | Architecture | Mobile |
|------|----------|-------------|--------|
| AxeOS Fleet Manager | JavaScript | Chrome extension, direct API calls | No (desktop) |
| OpenAxe Orchestrator | Python/Flask | Docker, polls AxeOS APIs | Web at localhost:5404 |
| antminer-monitor | Python/Flask | Self-hosted, polls miner APIs | Responsive web |
| Home Assistant integration | Python | HA plugin, 30s poll interval | Via HA mobile app |
| Grafana+InfluxDB stack | Mixed | Telegraf collectors → InfluxDB → Grafana | Grafana mobile |

### Key Architectural Patterns

1. **Cloud-relay model**: Local agent sends data to cloud; mobile reads cloud API. Requires internet.
2. **Local aggregator**: Service on LAN polls each miner's API, presents unified dashboard.
3. **Direct device API**: Client calls each miner's REST API directly from browser/app.
4. **Home automation**: Piggybacks on existing HA infrastructure + mobile app.

### Gap Analysis

**No existing tool combines:**
- Native mobile app (not responsive web)
- LAN-only operation (no cloud dependency)
- Multi-manufacturer support (Antminer + Whatsminer + Bitaxe + Mujina)
- Rust core (for sharing code with mining firmware)
- P2P connectivity (for NAT traversal without cloud)

The ehash mobile app with asic-rs integration would be the first to occupy this space.

## Part 3: Recommended Discovery Architecture for ehash Mobile

### Three-Tier Discovery Strategy

```
┌─────────────────────────────────────────────────────────┐
│                    ehash Mobile App                       │
├─────────────────────────────────────────────────────────┤
│                                                          │
│  Tier 1: Iroh mDNS (ehash ecosystem)                   │
│  ├── Translator discovery (existing)                     │
│  ├── Mujina instances (needs Iroh embed in mujina)      │
│  └── JDC/Mint (existing)                                │
│                                                          │
│  Tier 2: Android NSD / mDNS (Bitaxe)                   │
│  ├── AxeOS `_http._tcp` + `_axeos._sub._http._tcp`     │
│  └── Braiins OS `bosminer.local`                        │
│                                                          │
│  Tier 3: Subnet scan (traditional ASICs)                │
│  ├── Port 4028 → CGMiner/BMMiner/btminer               │
│  ├── Port 80 → HTTP fingerprinting                      │
│  └── Manual IP entry (always available)                  │
│                                                          │
└─────────────────────────────────────────────────────────┘
```

### Discovery Priority (fastest → most comprehensive)

1. **Instant**: Iroh mDNS events (passive listening, zero-cost, mutual auth)
2. **Fast (2-5s)**: Android NSD scan for `_http._tcp` services
3. **Slow (5-15s)**: Active subnet scan on ports 80 + 4028 (user-triggered)
4. **Manual**: IP address entry + probe (always available as fallback)

### Protocol After Discovery

| Discovered Via | Communication Protocol | Auth |
|---------------|----------------------|------|
| Iroh mDNS | Iroh QUIC (encrypted, E2E) | Ed25519 mutual |
| Android NSD (Bitaxe) | HTTP REST (LAN, unencrypted) | None |
| Subnet scan (Antminer) | CGMiner TCP socket | IP ACL |
| Subnet scan (Whatsminer) | btminerRPC (AES-encrypted) | Password |
| Subnet scan (Braiins) | gRPC | JWT token |
| Manual IP (Mujina HTTP) | HTTP REST (LAN) | None |
