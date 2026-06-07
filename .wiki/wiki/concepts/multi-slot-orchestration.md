---
title: "Multi-Slot Orchestration (Up to 4 Parallel Stacks)"
type: concept
tags: [orchestration, slots, ports, isolation, fedimint, multi-instance]
created: 2026-06-02
updated: 2026-06-02
confidence: high
sources:
  - 2026-06-02-multi-instance-slot-orchestration
  - 2026-06-02-json-persistence-patterns-rust-gui
---

# Multi-Slot Orchestration (Up to 4 Parallel Stacks)

Running up to 4 independent ehash stacks simultaneously, each with full isolation.

## Slot Model

Each slot is an isolated "project" (Docker Compose mental model):

```rust
struct Slot {
    id: u8,  // 0-3
    name: String,  // "mainnet-prod", "testnet-dev", etc.
    transport: Transport,  // Local, Ssh, or Iroh
    config: SlotConfig,
    state: SlotState,
    supervisor: SlotSupervisor,
}
```

## Port Allocation

ehash-dev uses 17 ports per stack. For 4 slots:

```rust
// At GUI startup, reserve one contiguous block
let base = portalloc::port_alloc(68)?;  // 4 * 17

// Each slot gets deterministic offsets
fn slot_base_port(global_base: u16, slot_id: u8) -> u16 {
    global_base + (slot_id as u16 * 17)
}

// Services within a slot use fixed offsets (matching ehash-dev)
fn bitcoind_rpc(slot_base: u16) -> u16 { slot_base + 0 }
fn bitcoind_p2p(slot_base: u16) -> u16 { slot_base + 1 }
fn pool_port(slot_base: u16) -> u16 { slot_base + 5 }
// ... etc (same offsets as DevConfig::allocate_ports)
```

Alternative: deterministic port derivation from slot name hash (ehash-dev already implements `deterministic_port_from_path()`).

## Data Directory Isolation

```
~/.local/state/ehash-gui/
├── slot-0/
│   ├── bitcoind/    # chain data
│   ├── mint/        # SQLite, keyset state
│   ├── ldk/         # channel state
│   └── logs/        # per-service log files
├── slot-1/
│   └── ...
├── slot-2/
│   └── ...
└── slot-3/
    └── ...
```

Ephemeral slots (testing): `/tmp/ehash-gui-slot-{id}-{random}/` cleared on explicit "clean" action.

## Shared Resources (Optional)

Some resources can optionally be shared across slots:

- **bitcoind**: Multiple slots can share one bitcoind (saves ~500MB RAM + disk). Configure by pointing slots to the same RPC endpoint.
- **LND/CLN**: Usually per-slot (different channel states, wallets)
- **Pool connection**: Could share upstream pool connection, but typically isolated

Config flag: `shared_bitcoind: Option<BitcoindEndpoint>` -- if set, slot skips starting its own bitcoind.

## Service Dependency DAG

```
                    ┌──────────┐
                    │ bitcoind │
                    └────┬─────┘
              ┌──────────┼──────────┐
              ▼          ▼          ▼
         ┌────────┐ ┌───────┐ ┌────────┐
         │  pool  │ │  lnd  │ │  cln   │
         └───┬────┘ └───────┘ └────────┘
             ▼
         ┌────────┐
         │  jds   │
         └───┬────┘
             ▼
     ┌───────────────┐
     │     jdc       │
     └──┬────────┬───┘
        ▼        ▼
┌────────────┐ ┌──────────┐
│ translator │ │ehash-mint│
└─────┬──────┘ └──────────┘
      ▼
┌──────────┐
│  mujina  │
└──────────┘
```

Startup: topological order (bitcoind first, leaves last).
Shutdown: reverse topological order (leaves first, bitcoind last).

## Slot Lifecycle

```
Created -> Configured -> Starting -> Running -> Stopping -> Stopped
                                        |
                                        v
                                   Degraded (some services failed)
```

- **Created**: slot defined in config, no processes running
- **Configured**: transport verified (SSH connection tested / Iroh peer discovered)
- **Starting**: services launching in dependency order
- **Running**: all services healthy
- **Degraded**: some services failed, others still running
- **Stopping**: shutdown in progress
- **Stopped**: all processes confirmed dead

## Resource Monitoring

Per-slot aggregate stats displayed in the GUI:

- Total CPU% (sum of all service PIDs in slot's process group)
- Total RSS memory
- Disk usage of slot data directory
- Network I/O (if measurable)
- Uptime since last full start

## See Also

- [[egui-daemon-dashboard-architecture]] -- GUI that displays and controls slots
- [[rust-process-supervision]] -- supervisor running within each slot
- [[json-state-persistence]] -- slot configuration persistence
- [[remote-connectivity-options]] -- each slot has its own transport
