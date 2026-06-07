---
title: "Prior Art: egui/iced Apps for Daemon and Process Management"
source: https://github.com/vv9k/dockeye + https://github.com/peters/horizon + https://github.com/wizardsardine/liana + https://github.com/pvolok/mprocs
type: article
tags: [egui, iced, gui, daemon-management, docker, bitcoin, prior-art]
ingested: 2026-06-02
quality: 5
summary: "Real-world Rust GUI apps managing processes: dockeye (egui+Docker), horizon (egui+SSH+terminals), liana (iced+bitcoind lifecycle), mprocs (TUI multi-process). Key patterns extracted."
---

# Prior Art: egui/iced Apps for Daemon and Process Management

## dockeye (egui + Docker) -- 411 stars

GitHub: https://github.com/vv9k/dockeye

- Built with egui (eframe 0.18) + tokio for async Docker API communication
- **Worker-channel architecture**: GUI sends `EventRequest` enums to background `DockerWorker`, gets `EventResponse` back
- `DockerWorker::spawn()` creates dedicated OS thread with tokio runtime, connected via channels
- Real-time log streaming (`LogsWorker`) and live container stats (`StatsWorker`)
- Clean separation: `src/app/` (UI views), `src/worker/` (background workers), `src/event.rs` (typed enums)

**Pattern**: Typed request/response enums over mpsc channels bridging async workers to egui render loop.

## horizon (egui + SSH + GPU terminals) -- 625 stars

GitHub: https://github.com/peters/horizon

- egui 0.33 + wgpu GPU-accelerated rendering + alacritty_terminal for terminal emulation
- Multiple concurrent terminal sessions on infinite canvas with workspaces
- **SSH/remote host management**: `remote_hosts.rs`, `ssh/` module with status tracking (Online/Offline/Unknown)
- Tailscale integration, host discovery from SSH config
- Panel types: Shell, SSH, Command (arbitrary), AI agent panels
- Architecture: `horizon-core` (session management, SSH, process spawning), `horizon-ui` (egui rendering)
- Session persistence to SQLite (workspaces, panel positions, scroll, history)

**Pattern**: Unified process type abstraction (local shell, SSH, command) rendered in identical panel UI.

## liana (iced + bitcoind lifecycle) -- 437 stars

GitHub: https://github.com/wizardsardine/liana

- Built with iced framework (wgpu backend, tokio integration)
- Two daemon modes: `EmbeddedDaemon` (in-process) and `ExternalDaemon` (JSONRPC over UDS)
- **bitcoind lifecycle management**: download binary with SHA256 verification, spawn via Command with `setsid()`, poll JSONRPC for readiness, graceful stop via RPC, fallback SIGKILL
- Lock file system for multi-instance coordination
- `Daemon` trait abstracts embedded vs external vs remote backends
- Version management: supports bitcoind 25.0 through 29.0, platform-specific downloads

**Pattern**: Trait-based daemon abstraction (embedded/external/remote) with full lifecycle (download, start, health-check, stop).

## mprocs (TUI multi-process) -- 2590 stars

GitHub: https://github.com/pvolok/mprocs

- Rust TUI running multiple commands in parallel with per-process output isolation
- Process lifecycle: start/stop/restart with auto-restart (prevents restart loops: 1-second exit guard)
- YAML config for process definitions (command, cwd, env, autorestart, log settings)
- Custom stop methods: signal-based (SIGTERM/SIGKILL), command-based, hardcoded
- Per-process scrollback buffer (default 1000 lines), optional file logging
- Remote control API for programmatic management

**Pattern**: Configuration-driven process definitions with customizable stop methods and scrollback buffers.

## Supporting Projects

- **hacknus/serial-monitor-rust** (243 stars): egui real-time data plotting from serial streams. Auto-reconnect, configurable data windows, persistent port config.
- **egui_logger** (66 stars) / **egui_tracing** (60 stars): Drop-in egui widgets for log/tracing display with filtering.
- **sniffnet** (37,892 stars): iced real-time network monitoring with live charts and notifications.
- **halloy** (4,201 stars): iced IRC client managing multiple network connections as background tasks.

## Key Architectural Patterns Extracted

1. **Worker-Channel** (dockeye): Dedicated thread + tokio runtime + typed mpsc request/response
2. **Embedded vs External Daemon** (liana): Trait abstraction for same GUI to start or connect to daemons
3. **Process Lifecycle** (liana bitcoind): Spawn + poll readiness + health-check + graceful stop + lock files
4. **Terminal Multiplexing** (horizon): alacritty engine per panel, workspaces, session persistence
5. **Real-time Streaming** (serial-monitor, sniffnet): Async producers feeding egui via channels with buffer caps
