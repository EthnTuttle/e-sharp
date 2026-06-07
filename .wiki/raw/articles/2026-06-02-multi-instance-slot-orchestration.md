---
title: "Multi-Instance Slot Orchestration Patterns"
source: https://github.com/fedimint/fedimint/blob/master/devimint/src/vars.rs + https://github.com/fedimint/fedimint/blob/master/devimint/src/external.rs + https://docs.docker.com/compose/how-tos/networking/
type: article
tags: [orchestration, multi-instance, slots, ports, fedimint, docker, isolation]
ingested: 2026-06-02
quality: 5
summary: "Port allocation (fedimint block-reserve pattern), service dependency graphs with health checks, data directory isolation, and the Docker Compose 'project = slot' mental model."
---

# Multi-Instance Slot Orchestration Patterns

## Fedimint devimint: Port Allocation

From `devimint/src/vars.rs`:
- `port_alloc(N)` reserves contiguous blocks of ports atomically
- Pre-reserves entire range for all instances: `port_alloc((PORTS_PER_FEDIMINTD * fed_size * num_feds))`
- Fixed offsets from base: `GATEWAY_PORT_OFFSET_LND: u16 = 3`, etc.
- Two modes: dynamic allocation via `port_alloc()` OR fixed base port override
- Environment variables (`FM_PORT_*`) make ports discoverable to children

### Mapping to ehash slots:
- ehash-dev uses 17 ports per stack (bitcoind: 5, pool: 1, jds: 1, jdc: 1, translator: 1, mint: 4, lnd: 3, cln: 1)
- 4 slots = `port_alloc(68)`, each slot gets `base + (slot_id * 17)`
- Deterministic mode: hash data_dir path (already implemented in ehash-dev)

## Fedimint devimint: Service Dependency Graph

From `devimint/src/external.rs`:
- Strict ordering: bitcoind first -> LND (needs bitcoind) -> esplora -> federation -> gateways
- Configuration templates: `format!(include_str!("cfg/bitcoin.conf"), rpc_port=...)` -- compile-time templates, runtime port interpolation
- Health checks: `poll()` with exponential backoff (50ms to 1s), 60s timeout
- `ControlFlow::Continue` for retryable errors, `ControlFlow::Break` for fatal
- Process reaping before spawn: ensures ports and file locks fully released

### ehash dependency chain:
```
bitcoind -> pool -> jds -> jdc -> translator -> mujina
                              \-> ehash-mint
                   lnd (parallel to above, needs only bitcoind)
                   cln (parallel, needs only bitcoind)
```

## Fedimint devimint: Multi-Instance Pattern

From `devimint/src/devfed.rs`:
- `JitTryAnyhow<Arc<T>>` -- lazy initialization, defers until dependencies satisfied
- Instances distinguished by index: `Gatewayd::new(&process_mgr, node, index)` -> `"gatewayd-ldk-0"`
- Service discovery via invite codes (no hard-coded addresses)
- `fast_terminate()` -- parallel cleanup using `spawn_drop()` to avoid sequential teardown
- `num_feds` parameter at top level controls instance count

## Docker Compose: Project = Slot Model

- Each project gets isolated network `<project-name>_default`
- `COMPOSE_PROJECT_NAME` is the single key isolating everything: networks, volumes, container names
- Services within a project discover each other by name (DNS-based)
- Cross-project sharing requires explicit `external: true` declarations
- Dynamic port assignment available (`docker compose port`)

### Mapping to ehash GUI:
- Slot ID = project name = isolation boundary
- Each slot: own ports, own data dir, own process group
- Optional: share one bitcoind across slots (explicit cross-slot config, like Docker external networks)

## Data Directory Isolation

- Per-slot subdirs: `~/.local/state/ehash-gui/slot-{id}/`
- XDG compliance via `directories` crate
- Ephemeral slots: `/tmp/ehash-gui-slot-{id}-{random}/` (like ehash-dev's temp dirs)
- ehash-dev already does this: `default_data_dir()` generates unique temp paths

## Resource Monitoring

- Track per-slot PID groups
- `/proc/{pid}/stat` for CPU usage
- `/proc/{pid}/status` for memory (VmRSS)
- Linux-specific but sufficient for dev/production daemon tooling

## Tokio Process Management

- `kill_on_drop(true)`: SIGKILL children when handle drops (prevents orphans)
- `process_group(0)`: isolate from terminal signals
- `tokio::join!` / `FuturesUnordered`: parallel start/stop of services within a slot
