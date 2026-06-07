---
title: "ehash-gui: Daemon Manager Tool"
type: topic
tags: [egui, gui, daemon-management, orchestration, ssh, iroh, slots]
created: 2026-06-02
updated: 2026-06-02
confidence: high
sources:
  - 2026-06-02-egui-eframe-app-architecture
  - 2026-06-02-rust-ssh-crates-comparison
  - 2026-06-02-iroh-p2p-networking-for-remote-control
  - 2026-06-02-rust-process-supervision-patterns
  - 2026-06-02-egui-daemon-manager-prior-art
  - 2026-06-02-json-persistence-patterns-rust-gui
  - 2026-06-02-multi-instance-slot-orchestration
  - 2026-06-02-rust-gui-framework-comparison
---

# ehash-gui: Daemon Manager Tool

A Rust egui desktop application for running and managing ehash daemon stacks on localhost or remote machines via SSH/Iroh. Supports up to 4 independent "slots" (parallel stacks) with JSON persistence for restart recovery.

## Concept

The ehash stack (bitcoind, pool, jds, jdc, translator, ehash-mint, mujina, lnd, cln) currently runs via `ehash-dev` CLI + TUI. The GUI tool provides:

1. **Visual process management**: start/stop/restart individual services or entire slots
2. **Real-time log streaming**: per-service log viewers with scrollback
3. **Remote connectivity**: manage daemons on SSH-accessible or Iroh-connected hosts
4. **Multi-slot isolation**: run up to 4 independent stacks with isolated ports and data
5. **Restart recovery**: JSON state persists enough to reconnect after GUI restart

## Architecture Overview

```
┌─────────────────────────────────────────────┐
│               egui Render Loop               │
│  (immediate mode, polls channels each frame) │
└──────────────────────┬──────────────────────┘
                       │ std::sync::mpsc
                       ▼
┌─────────────────────────────────────────────┐
│            Tokio Runtime (background)        │
│  ┌─────────┐ ┌─────────┐ ┌─────────┐       │
│  │ Slot 0  │ │ Slot 1  │ │ Slot 2  │ ...   │
│  │Supervisor│ │Supervisor│ │Supervisor│       │
│  └────┬────┘ └────┬────┘ └────┬────┘       │
│       │            │            │            │
│  ┌────▼────┐ ┌────▼────┐ ┌────▼────┐       │
│  │ Local   │ │   SSH   │ │  Iroh   │       │
│  │Executor │ │Executor │ │Executor │       │
│  └─────────┘ └─────────┘ └─────────┘       │
└─────────────────────────────────────────────┘
```

## Key Design Decisions

### Why egui?

- Fastest iteration cycle for a Rust-only developer tool
- Proven by dockeye (Docker GUI), horizon (SSH terminal manager), Chipmunk (log viewer)
- Context is Send+Sync+Clone -- trivial async integration
- Good enough for internal/developer-facing tooling
- If remote browser access becomes critical later, consider migrating to Dioxus fullstack or adding axum+htmx alongside

### Why dual transport (SSH + Iroh)?

- **SSH**: zero setup for machines already accessible (VPS, home lab with port forwarding)
- **Iroh**: NAT traversal without port forwarding (home miners, laptops, dynamic IPs)
- Both share the same `DaemonController` trait -- GUI doesn't care which transport

### Why 4 slots max?

- Covers common scenarios: dev + testnet + mainnet + spare
- Bounded UI complexity (tabs, not infinite scroll)
- Resource-reasonable: 4 * 17 = 68 ports, manageable memory/CPU

## Crate Dependencies (Key)

| Crate | Purpose | Version |
|-------|---------|---------|
| eframe | GUI framework | 0.34+ |
| egui_dock | Dockable tabs | latest |
| tokio | Async runtime | 1.x |
| openssh | SSH remote exec | 0.11+ |
| iroh | P2P connectivity | 1.0-rc+ |
| irpc | Typed RPC over iroh | 0.16+ |
| process-wrap | Process group spawning | latest |
| serde_json | State persistence | 1.x |
| tempfile | Atomic file writes | 3.x |
| directories | XDG paths | 6.x |
| keyring | Secure credential storage | 3.x |
| portalloc | Port reservation | (workspace) |

## Relationship to ehash-dev

`ehash-gui` reuses patterns from `ehash-dev` but is a separate binary:

- **Shared**: Service definitions, port allocation logic, config templates, startup ordering
- **New in GUI**: Multi-slot, remote execution, visual status, persistence layer
- **Not replaced**: `ehash-dev` remains the CLI/test tool; GUI is for operators

Potential refactor: extract `ehash-dev`'s `services/` and `process/` modules into a shared `ehash-supervisor` crate used by both.

## Articles

- [[egui-daemon-dashboard-architecture]] -- GUI structure, layout, worker-channel pattern
- [[remote-connectivity-options]] -- SSH vs Iroh comparison, trait design, embedded endpoint architecture
- [[rust-process-supervision]] -- process-wrap, state machine, graceful shutdown
- [[multi-slot-orchestration]] -- port allocation, data isolation, dependency DAG
- [[json-state-persistence]] -- config/state file format, atomic writes, recovery
- [[gui-reconnection-architecture]] -- logs to files, PID validation, optional supervisor, phased reconnection

## Resolved Questions

1. **Iroh placement**: Embed one Endpoint per daemon (not a standalone agent). Iroh is designed as an embedded library; 2 UDP sockets per endpoint is trivial overhead. GUI connects to each daemon's NodeId directly.
2. **Log persistence**: Write to disk always (not pipes). Required for GUI reconnection -- if GUI dies, daemons keep writing to files. GUI tails files via inotify.
3. **Reconnection**: GUI is a client, not the owner. Spawn with `process_group(0)`, no `kill_on_drop`. Persist PIDs + log paths in state.json. Validate via `/proc/<pid>/cmdline` on restart.

## Open Questions

1. Should ehash-gui be a new crate in the workspace or a separate repo?
2. Shared bitcoind across slots: worth the complexity or just run separate instances?
3. Auto-update: should the GUI download/manage binary versions (like liana does for bitcoind)?
4. Should the optional persistent supervisor (Phase 2) be a separate binary or a mode of ehash-gui itself (`ehash-gui --supervisor`)?
