---
title: "Playbook: ehash-gui Daemon Manager"
type: playbook
created: 2026-06-02
topic: ehash-gui-daemon-manager
sources: 8
articles: 5
---

# Playbook: ehash-gui Daemon Manager

## Summary

Build an egui desktop application (`ehash-gui`) that manages ehash daemon stacks on localhost or remote machines (SSH/Iroh). Supports 4 parallel "slots" with JSON persistence for restart recovery.

## Recommended Crate Stack

```toml
[dependencies]
eframe = { version = "0.34", features = ["persistence"] }
egui_dock = "0.16"
tokio = { version = "1", features = ["full"] }
openssh = "0.11"
iroh = "1.0.0-rc"
irpc = "0.16"
process-wrap = { version = "8", features = ["tokio1"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
tempfile = "3"
directories = "6"
keyring = "3"
tracing = "0.1"
tracing-subscriber = "0.3"
```

## Implementation Phases

### Phase 1: Local Single-Slot (MVP)

1. Create `crates/ehash-gui/` with eframe skeleton
2. Implement `EhashGui` App struct with left panel (service list) + central panel (log viewer)
3. Port ehash-dev's `ProcessHandle` into a tokio supervisor with state machine
4. Worker-channel bridge: typed `SlotCommand`/`SlotEvent` enums over mpsc
5. JSON persistence: save/load slot state with atomic writes
6. Status indicators: colored dots per service, log ScrollArea with ring buffer

### Phase 2: Multi-Slot

1. Add slot tabs in TopPanel (up to 4)
2. Port allocation: `portalloc::port_alloc(68)` at startup, 17 ports per slot
3. Isolated data directories per slot under `~/.local/state/ehash-gui/`
4. Parallel slot supervisors (each slot has independent tokio task tree)
5. Config UI: add/remove/configure slots

### Phase 3: SSH Remote

1. Add `openssh::Session` as transport backend
2. Implement `SshExecutor` (spawn commands via session, stream stdout)
3. Connection profile UI: host, user, credential reference
4. Credential storage via `keyring` crate
5. PID tracking for remote process lifecycle (can't rely on Drop)

### Phase 4: Iroh Remote

1. Add `iroh::Endpoint` to the GUI binary
2. Define `DaemonService` RPC interface via irpc macros
3. Build `ehash-agent` binary that runs on remote hosts
4. Implement `IrohExecutor` connecting by NodeId
5. NAT traversal "just works" -- test with machines behind NATs
6. Connection bootstrapping UI: paste NodeId or scan ticket

### Phase 5: Polish

1. egui_dock for power-user dockable layouts
2. Resource monitoring (CPU/RAM per slot from /proc)
3. Auto-restart policies (configurable per service)
4. Hot-reload config.json via notify crate
5. Log search/filter within ScrollArea
6. Export logs to file

## Key Architecture Patterns

### Worker-Channel (from dockeye)
```rust
// GUI thread sends commands:
cmd_tx.send(SlotCommand::StartService { slot: 0, service: ServiceId::EhashMint })?;

// Background supervisor receives and acts:
while let Ok(cmd) = cmd_rx.recv() {
    match cmd {
        SlotCommand::StartService { slot, service } => {
            supervisor.start(service).await?;
            event_tx.send(SlotEvent::ServiceStateChanged { .. })?;
            ctx.request_repaint();
        }
    }
}
```

### Executor Trait (from openssh OverSsh)
```rust
#[async_trait]
trait Executor: Send + Sync {
    async fn spawn(&self, cmd: ServiceCommand) -> Result<ManagedProcess>;
    async fn kill(&self, pid: u32) -> Result<()>;
    async fn is_alive(&self, pid: u32) -> Result<bool>;
}
```

### Atomic State Persistence
```rust
fn save_state(state: &AppState) -> Result<()> {
    let dir = directories::ProjectDirs::from("com", "PioneerHash", "ehash-gui")
        .unwrap().state_dir().unwrap().to_owned();
    let tmp = NamedTempFile::new_in(&dir)?;
    serde_json::to_writer_pretty(&tmp, state)?;
    tmp.persist(dir.join("state.json"))?;
    Ok(())
}
```

## Prior Art Reference

| Project | Framework | Pattern to Borrow |
|---------|-----------|-------------------|
| dockeye | egui | Worker-channel architecture, typed request/response |
| horizon | egui | SSH host management, terminal multiplexing |
| liana | iced | Daemon trait (embedded/external), bitcoind lifecycle |
| mprocs | TUI | YAML process definitions, custom stop methods |
| fedimint devimint | CLI | Port block allocation, dependency graph, parallel teardown |

## Risks and Mitigations

| Risk | Mitigation |
|------|-----------|
| egui log ScrollArea performance with large buffers | Virtualized scrolling (only render visible lines), cap ring buffer at 1000 lines |
| SSH connection drops | Reconnection logic with exponential backoff; show "disconnected" state clearly |
| Iroh relay latency | Direct P2P hole-punching; relay is fallback only |
| Orphan remote processes after GUI crash | PID tracking in state.json; reconnect-or-kill on next startup |
| Port conflicts between slots | Atomic block allocation via portalloc; health check before "ready" |
