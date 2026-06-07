---
title: "GUI Reconnection Patterns for Running Daemons"
source: https://man7.org/linux/man-pages/man1/tmux.1.html + https://github.com/Unitech/pm2 + https://man7.org/linux/man-pages/man7/cgroups.7.html
type: article
tags: [reconnection, process-management, persistence, logs, supervisor]
ingested: 2026-06-02
quality: 5
summary: "GUI must be a client (not owner) of daemons. Logs to files (not pipes), PID validation via /proc, optional persistent supervisor. Phased: file-based reconnection first, supervisor later."
---

# GUI Reconnection Patterns for Running Daemons

## Core Principle: GUI Is a Client, Not an Owner

The GUI should NEVER be the direct parent of long-lived daemons. If it is, daemon stdout pipes break when the GUI dies, and daemons receive SIGPIPE.

## Critical Architecture Decision: Logs to Files

```rust
// WRONG (breaks on GUI death):
cmd.stdout(Stdio::piped())  // pipe FD dies with parent → SIGPIPE

// CORRECT:
let log_file = File::create(&log_path)?;
cmd.stdout(log_file.try_clone()?)
   .stderr(log_file.try_clone()?)
```

The GUI tails log files (via `notify` crate inotify events), never holds the pipe endpoint. If GUI dies, daemons keep writing to files. On restart, GUI seeks to end and resumes tailing.

## Process Spawning for Survivability

```rust
use std::os::unix::process::CommandExt;

command
    .process_group(0)       // new process group, won't get parent's signals
    // Do NOT set kill_on_drop(true)
    .stdout(log_file.try_clone()?)
    .stderr(log_file.try_clone()?)
```

Remove `kill_on_drop(true)` — children must survive parent death. Use explicit stop commands instead.

## PID Validation on Reconnect

```rust
fn validate_process(pid: u32, expected_binary: &str) -> bool {
    // Check alive (signal 0 = existence check)
    if nix::sys::signal::kill(Pid::from_raw(pid as i32), None).is_err() {
        return false;
    }
    // Verify identity (PID recycling protection)
    let cmdline = std::fs::read_to_string(format!("/proc/{}/cmdline", pid))
        .unwrap_or_default();
    cmdline.contains(expected_binary)
}
```

## Reconnection Sequence (Local)

1. Read `state.json` for last-known PIDs, ports, log paths
2. For each service PID: call `kill(pid, None)` + verify `/proc/<pid>/cmdline`
3. If alive and matches: mark as "running", start tailing log file from last offset
4. If dead: mark as "stopped", offer restart in GUI
5. Update `state.json` with reconciled reality

## Reconnection Sequence (Remote)

- **SSH**: Store remote PID in state JSON. On reconnect, run `kill -0 <pid>` over SSH to validate. Re-establish log tailing via `tail -f` over SSH.
- **Iroh**: The daemon itself IS the endpoint (embedded pattern). GUI just reconnects to the daemon's NodeId — if the daemon is alive, the iroh connection succeeds. If dead, connection fails → mark as stopped.

## Architecture Options

### Option A: No Supervisor (MVP — Recommended First)

- GUI spawns processes with `process_group(0)`, writes to log files
- Persists PIDs + metadata to JSON on spawn
- On restart: validates PIDs, tails logs, resumes monitoring
- Explicit stop: GUI sends SIGTERM via `kill(pid, signal)`

### Option B: Persistent Supervisor Daemon (Production)

```
┌──────────────┐         ┌─────────────────┐         ┌──────────┐
│   ehash-gui  │◄──UDS──►│  ehash-supervisor│──fork──►│ daemons  │
│   (client)   │         │  (persistent)    │         └──────────┘
└──────────────┘         └─────────────────┘
```

- `ehash-supervisor` is long-lived, detached from terminal
- Exposes Unix domain socket for local control, Iroh endpoint for remote
- GUI connects to supervisor on startup; if not running, auto-launches one
- Supervisor owns all child processes, manages log files, tracks state
- PM2's "God daemon" + tmux server pattern

### Option C: Iroh Agent as Supervisor (Remote)

For remote slots, the `ehash-agent` binary (or embedded iroh in daemons) IS the supervisor. GUI connects over Iroh — reconnection is just re-establishing the QUIC connection.

## State File for Reconnection

```json
{
  "slots": [{
    "id": 0,
    "services": {
      "bitcoind": {
        "pid": 23456,
        "binary": "bitcoin-node",
        "log_file": "/path/to/slot-0/logs/bitcoind.log",
        "log_offset": 1048576,
        "port": 18443,
        "started_at": "2026-06-02T10:00:00Z"
      }
    }
  }]
}
```

## External Death Detection

- Poll `kill(pid, None)` every 2-5 seconds
- On Linux: `pidfd_open()` + `poll()` for instant notification (zero-cost when alive)
- Check dmesg/journal for OOM kills on unexpected death
- Mark as "stopped externally" in UI (distinct from user-initiated stop)

## Log Tailing After Reconnect

```rust
let mut file = File::open(&log_path)?;
file.seek(SeekFrom::Start(last_known_offset))?;
// Or tail last 8KB for immediate context:
// file.seek(SeekFrom::End(-8192))?;

// Then follow with inotify via notify crate
let watcher = notify::recommended_watcher(move |event| {
    // Read new data, send to GUI
})?;
watcher.watch(&log_path, RecursiveMode::NonRecursive)?;
```

## Phased Implementation

1. **Phase 1 (MVP)**: Change `ProcessHandle` to write stdout to files, remove `kill_on_drop`, persist PIDs to JSON, validate on startup, tail files
2. **Phase 2**: Extract supervisor into separate long-lived process with UDS RPC
3. **Phase 3**: For remote, Iroh-embedded daemons or `ehash-agent` serve as supervisor; GUI connects over QUIC
