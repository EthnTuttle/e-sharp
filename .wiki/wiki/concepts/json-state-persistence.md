---
title: "JSON State Persistence for ehash-gui"
type: concept
tags: [persistence, json, config, serde, xdg, keyring]
created: 2026-06-02
updated: 2026-06-02
confidence: high
sources:
  - 2026-06-02-json-persistence-patterns-rust-gui
---

# JSON State Persistence for ehash-gui

Simple JSON-based persistence enabling the tool to restart and reconnect to running daemons.

## File Layout

```
~/.config/ehash-gui/
├── config.json          # User-editable slot definitions and preferences
└── connections/
    ├── prod-miner.json  # Connection profile (no secrets)
    └── testnet.json

~/.local/state/ehash-gui/
├── state.json           # Runtime state (PIDs, ports, last-seen)
├── slot-0/              # Per-slot persistent data
├── slot-1/
├── slot-2/
└── slot-3/
```

## Config Schema

```json
{
  "version": 1,
  "slots": [
    {
      "id": 0,
      "name": "local-dev",
      "transport": { "type": "local" },
      "services": ["bitcoind", "pool", "jds", "jdc", "translator", "ehash-mint", "mujina"],
      "solo_mode": false,
      "data_dir": null,
      "port_mode": "dynamic"
    },
    {
      "id": 1,
      "name": "prod-miner",
      "transport": {
        "type": "ssh",
        "host": "miner.example.com",
        "user": "ehash",
        "credential_id": "prod-miner-key"
      },
      "services": ["jdc", "translator", "ehash-mint"],
      "shared_bitcoind": "10.0.0.1:18443"
    },
    {
      "id": 2,
      "name": "home-rig",
      "transport": {
        "type": "iroh",
        "node_id": "abc123...",
        "relay_url": "https://relay.iroh.network"
      },
      "services": ["bitcoind", "jdc", "translator", "ehash-mint", "mujina"]
    }
  ],
  "preferences": {
    "log_lines": 1000,
    "auto_restart": true,
    "theme": "dark"
  }
}
```

## State Schema (runtime, not user-edited)

```json
{
  "version": 1,
  "slots": [
    {
      "id": 0,
      "status": "running",
      "services": {
        "bitcoind": { "pid": 12345, "port": 10000, "state": "running", "started_at": "2026-06-02T10:00:00Z" },
        "pool": { "pid": 12346, "port": 10005, "state": "running" },
        "ehash-mint": { "pid": 12350, "port": 10009, "state": "running" }
      },
      "port_base": 10000,
      "data_dir": "/home/user/.local/state/ehash-gui/slot-0"
    }
  ],
  "last_active_slot": 0,
  "last_shutdown": "2026-06-02T09:55:00Z"
}
```

## Atomic Write Pattern

```rust
use tempfile::NamedTempFile;

fn save_state(state: &AppState, path: &Path) -> Result<()> {
    let dir = path.parent().unwrap();
    let tmp = NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&tmp, state)?;
    tmp.persist(path)?;
    Ok(())
}
```

Write to temp file in same directory, then atomic `rename(2)`. Crash-safe: old file survives if write interrupted.

## Startup Recovery

On launch:
1. Read `config.json` for slot definitions
2. Read `state.json` for last-known PIDs and ports
3. For each slot marked "running" in state:
   - Check if PIDs are still alive (`/proc/{pid}/cmdline` matches expected binary)
   - If alive: reconnect (reattach log streams, resume monitoring)
   - If dead: mark as "stopped", clean up stale PID entries
4. Update `state.json` with reconciled reality

## Schema Evolution

All structs use `#[serde(default)]` on every field:
```rust
#[derive(Serialize, Deserialize)]
struct SlotConfig {
    #[serde(default)]
    id: u8,
    #[serde(default)]
    name: String,
    #[serde(default)]
    transport: Transport,
    // New fields get Default when loading old config versions
    #[serde(default)]
    auto_restart: bool,
}
```

`"version"` field at top level enables migration logic when breaking changes are needed.

## Credential Storage

Secrets never stored in JSON files. Connection profiles reference credentials by ID:
```rust
let entry = keyring::Entry::new("ehash-gui", &config.credential_id)?;
let key = entry.get_password()?;
```

Uses OS keyring: Secret Service (Linux), Keychain (macOS), Credential Manager (Windows).

## Interaction with egui Storage

- **egui handles**: window positions, panel sizes, dock layout, collapse states (automatic RON persistence)
- **Custom JSON handles**: slot definitions, service state, connection profiles, port assignments
- Separation prevents coupling daemon state to UI framework internals

## See Also

- [[egui-daemon-dashboard-architecture]] -- GUI that reads/writes this state
- [[multi-slot-orchestration]] -- what gets persisted per slot
- [[remote-connectivity-options]] -- connection profiles stored here
