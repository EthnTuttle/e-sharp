---
title: "JSON Persistence Patterns for Rust GUI Applications"
source: https://docs.rs/directories + https://docs.rs/tempfile + https://docs.rs/notify + https://docs.rs/keyring + https://docs.rs/serde_json
type: article
tags: [persistence, json, serde, config, state, xdg, security, rust]
ingested: 2026-06-02
quality: 5
summary: "XDG directory layout, atomic write-then-rename, hot-reload via notify, secure credential storage via keyring, and schema evolution with serde defaults."
---

# JSON Persistence Patterns for Rust GUI Applications

## Directory Layout (directories crate)

`ProjectDirs::from("com", "PioneerHash", "ehash-gui")` gives XDG-compliant paths:

| Purpose | Linux Path | What Goes Here |
|---------|-----------|----------------|
| Config | `~/.config/ehash-gui/` | User-editable: slot definitions, connection profiles |
| Data | `~/.local/share/ehash-gui/` | Long-lived: wallet data, downloaded binaries |
| State | `~/.local/state/ehash-gui/` | Runtime: last-known PIDs, ports, connection status |
| Cache | `~/.cache/ehash-gui/` | Regenerable: build artifacts, temporary downloads |
| Runtime | `/run/user/UID/ehash-gui/` | Ephemeral: PID files, Unix sockets (cleared on reboot) |

## Atomic Write Pattern (tempfile crate)

```rust
use tempfile::NamedTempFile;
use serde_json;

let state_path = state_dir.join("state.json");
let tmp = NamedTempFile::new_in(state_dir)?;
serde_json::to_writer_pretty(&tmp, &state)?;
tmp.persist(&state_path)?;
```

- Write to temp file in SAME directory, then atomic rename
- If process crashes mid-write, old file remains intact
- `persist()` uses `rename(2)` which is atomic on POSIX filesystems
- Cross-platform via `atomicwrites` crate (`AllowOverwrite`/`DisallowOverwrite`)

## Schema Evolution (serde_json)

```rust
#[derive(Serialize, Deserialize)]
struct SlotState {
    #[serde(default)]
    services: Vec<ServiceInfo>,
    #[serde(default)]
    ports: HashMap<String, u16>,
    #[serde(default)]
    data_dir: PathBuf,
    #[serde(default)]
    remote_host: Option<RemoteHost>,
    #[serde(default)]
    last_seen: Option<DateTime<Utc>>,
}
```

- `#[serde(default)]` on all fields enables forward-compatible state files
- New fields get their Default when loading old state
- `serde_json::from_reader(file)` streams parsing without intermediate String
- `serde_json::to_writer_pretty(file, &state)` for human-readable output
- `Value` enum for untyped access when needed

## egui's Built-in Storage

- eframe stores persistence as `app.ron` (RON format) in `~/.local/share/APP_ID/`
- Storage trait: `get_string(key)`, `set_string(key, value)`, `flush()`
- Atomic write: flush spawns background thread, writes via BufWriter
- Automatically persists egui Memory (window positions, panel sizes, collapsing headers)
- **Recommendation**: Let egui handle UI layout; use separate JSON for app-level daemon state

## Hot-Reload (notify crate)

- `recommended_watcher()` auto-selects inotify (Linux) / FSEvents (macOS)
- `notify-debouncer-full` batches events with configurable timeout (2s recommended)
- Deduplicates Create+Modify events, matches rename pairs
- Pattern: watch `config.json`, on settled Modify re-read and apply without restart
- Limitation: NFS may not emit events -- use `PollWatcher` fallback

## Secure Credential Storage (keyring crate)

```rust
let entry = keyring::Entry::new("ehash-gui", "slot-1-ssh-key")?;
entry.set_password(&key_passphrase)?;
let pass = entry.get_password()?;
```

- OS-native secure storage (Secret Service on Linux, Keychain on macOS)
- Thread-safe (Send + Sync), returns `NoEntry` error gracefully
- Pattern: config JSON has credential reference ID, actual secret in keyring
- `new_with_target(target, service, user)` for organizing per-slot credentials

## What to Persist vs Reconstruct

**PERSIST**: slot definitions, configured services per slot, data directories, remote host addresses, port preferences, UI layout (via egui Storage)

**RECONSTRUCT on startup**: actual PID liveness (check `/proc/PID`), port availability (try bind), connection status (probe daemon), process health
