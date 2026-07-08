---
title: "asic-rs: Rust Crate for Multi-Manufacturer ASIC Miner Management"
source: https://github.com/256foundation/asic-rs
type: article
tags: [asic-rs, rust, miner-management, cgminer, antminer, whatsminer, bitaxe, braiins, 256-foundation, crates-io]
ingested: 2026-07-07
confidence: high
summary: "asic-rs (crates.io, v0.7.2, 256 Foundation) is a published async Rust library for unified management of Bitcoin ASIC miners. Supports Antminer, Whatsminer, Avalon, Bitaxe, NerdAxe plus firmware variants (BraiinsOS, VNish, LuxOS, EPic, Marathon, HiveOS). Provides polymorphic `Box<dyn Miner>` trait with pool management, fan control, frequency/power tuning, restart, LED locate, and mining pause/resume. Same org that produces Mujina Mining Firmware."
---

# asic-rs: Rust Crate for Multi-Manufacturer ASIC Miner Management

## Overview

`asic-rs` is an async Rust library published on crates.io (v0.7.2, ~457 commits, 43 stars) by the **256 Foundation** — the same organization behind Mujina Mining Firmware. It provides a unified abstraction layer for discovering, monitoring, and configuring Bitcoin ASIC miners from multiple manufacturers.

Repository: https://github.com/256foundation/asic-rs
Crate: https://crates.io/crates/asic-rs

## Supported Hardware

| Manufacturer | Models | Protocol Used |
|-------------|--------|---------------|
| Bitmain (Antminer) | S-series, T-series | CGMiner API (4028) + HTTP |
| MicroBT (Whatsminer) | M-series | btminerRPC (AES-encrypted 4028) |
| Canaan (Avalon) | A-series | CGMiner API variant |
| Bitaxe | All models | AxeOS HTTP REST |
| NerdAxe | All models | HTTP REST (AxeOS-derived) |

## Supported Firmware Variants

- Braiins OS (BOS+)
- VNish
- LuxOS
- EPic (ePIC blockchain)
- Marathon firmware
- HiveOS firmware

## Core Architecture

### Trait: `Miner`

Polymorphic trait providing unified interface across all hardware:

```rust
// Conceptual — actual API based on crate docs
trait Miner: Send + Sync {
    async fn get_data(&self) -> Result<MinerData>;
    async fn set_pools(&self, config: PoolGroupConfig) -> Result<()>;
    async fn set_fan(&self, config: FanConfig) -> Result<()>;
    async fn set_tuning(&self, config: TuningConfig) -> Result<()>;
    async fn restart(&self) -> Result<()>;
    async fn pause(&self) -> Result<()>;
    async fn resume(&self) -> Result<()>;
    async fn identify(&self) -> Result<()>; // LED blink
}
```

### Factory: `MinerFactory`

Discovery and instantiation — given an IP address, probes the device to detect manufacturer and firmware variant, then returns a `Box<dyn Miner>`.

### Data Model: `MinerData`

Unified telemetry regardless of underlying hardware:
- Hashrate (total + per-board/chain)
- Temperature sensors
- Fan speeds
- Power consumption
- Pool configuration
- Share statistics
- Uptime

### Configuration Types

- `PoolGroupConfig` — pool URLs, users, passwords, priority/quota
- `FanConfig` — mode (auto/manual), target percentage, target temperature
- `TuningConfig` — frequency, voltage, power target, performance mode

## Relationship to Mujina

Both `asic-rs` and Mujina are 256 Foundation projects:

- **Mujina**: Mining *firmware* that runs ON the mining hardware (directly controls ASICs via serial/USB). Has its own API server at `/api/v0/`.
- **asic-rs**: Management *client* that talks TO mining hardware over the network. Speaks each manufacturer's protocol (CGMiner, HTTP REST, encrypted btminerRPC).

They are complementary:
- A Mujina-powered miner exposes the Mujina HTTP API
- asic-rs could be extended to support Mujina's API as another backend
- Both serve different roles in a fleet: firmware vs management

## MCP Server: asic-rs-mcp

An MCP (Model Context Protocol) server wrapping asic-rs, providing 29 tools for LLM-driven miner management:
- Device discovery and scanning
- Telemetry retrieval
- Configuration updates
- Fleet-wide operations

Repository: https://github.com/s0kil/asic-rs-mcp

## Integration Opportunities for ehash Mobile

### Direct integration path:
1. Add `asic-rs` as dependency to `ehash-mobile-core`
2. Expose key operations via UniFFI to Kotlin
3. Phone can manage ANY miner on the network, not just Bitaxe

### Key benefits:
- **Multi-manufacturer support** without implementing each protocol separately
- **Async/tokio native** — matches existing `ehash-mobile-core` runtime
- **Same ecosystem** as Mujina — likely to support Mujina's API natively
- **crates.io published** — stable dependency, semver'd

### Considerations:
- Binary size impact (supports many protocols — check feature flags)
- Network connectivity: all protocols require LAN access (no NAT traversal)
- Discovery: asic-rs likely has its own scanning (IP range + port probe)
- Overlap with existing `BitaxeApiClient` in Kotlin (asic-rs supports Bitaxe too)

## Other Rust Miner Libraries

| Library | Status | Notes |
|---------|--------|-------|
| asic-rs | Active (v0.7.2) | Most comprehensive, published on crates.io |
| libminer | Early/minimal | "Async library to abstract miner control" |
| miner-scanner | Minimal | LAN scanner for Antminer/Whatsminer/Avalon/Bitaxe |
| asic-miner-scanner | Unknown | Scanner utility |
| asic-discover | Unknown | Discovery with telemetry and inventory DB |

asic-rs is the clear winner — it's the only one actively maintained and published.
