---
title: "GUI Reconnection Architecture"
type: concept
tags: [reconnection, persistence, process-management, supervisor, logs]
created: 2026-06-02
updated: 2026-06-02
confidence: high
sources:
  - 2026-06-02-gui-reconnection-to-running-daemons
---

# GUI Reconnection Architecture

How ehash-gui reconnects to already-running daemons after restart (crash, update, or intentional close).

## Core Principle

The GUI is a **client**, not the process owner. Daemons must survive GUI death.

## Critical Requirements

1. **Logs to files, never pipes.** If stdout is piped to the GUI, the pipe breaks when GUI dies → daemon gets SIGPIPE. Always redirect to log files; GUI tails files.
2. **No kill_on_drop.** Children must survive parent death. Use explicit stop commands.
3. **Process group isolation.** Spawn with `process_group(0)` so daemons don't receive terminal signals meant for the GUI.

## Spawning for Survivability

```rust
let log_path = slot_dir.join("logs").join(format!("{}.log", service_name));
let log_file = File::create(&log_path)?;

let child = TokioCommand::new(&binary)
    .args(&args)
    .process_group(0)           // isolated from parent signals
    .stdout(log_file.try_clone()?)
    .stderr(log_file.try_clone()?)
    .spawn()?;

// Persist immediately after successful spawn
state.services.insert(service_id, ServiceState {
    pid: child.id().unwrap(),
    binary: binary.clone(),
    log_file: log_path,
    log_offset: 0,
    started_at: Utc::now(),
});
save_state_atomic(&state)?;
```

## Reconnection Sequence (Local)

On GUI startup:

1. Read `state.json` for last-known PIDs, ports, log paths
2. For each service marked "running":
   - `kill(pid, None)` — existence check (signal 0)
   - Read `/proc/<pid>/cmdline` — verify same binary (PID recycling protection)
3. If alive and matches: resume monitoring, tail log file from `log_offset`
4. If dead: mark "stopped", offer restart in UI
5. Save reconciled state

```rust
fn validate_process(pid: u32, expected_binary: &str) -> bool {
    if nix::sys::signal::kill(Pid::from_raw(pid as i32), None).is_err() {
        return false;
    }
    let cmdline = std::fs::read_to_string(format!("/proc/{}/cmdline", pid))
        .unwrap_or_default();
    cmdline.contains(expected_binary)
}
```

## Reconnection Sequence (Remote)

- **SSH slots**: Run `kill -0 <pid>` over SSH session. Re-establish `tail -f` for log streaming.
- **Iroh slots**: Attempt connection to daemon's NodeId. If connection succeeds → daemon is alive. If fails → daemon is dead. No PID checking needed — Iroh connection IS the liveness proof.

## Log Tailing

```rust
// Resume from last known offset
let mut file = File::open(&log_path)?;
file.seek(SeekFrom::Start(state.log_offset))?;

// Or tail last 8KB for immediate context on fresh connect
file.seek(SeekFrom::End(-8192))?;

// Follow new writes via inotify
let watcher = notify::recommended_watcher(|event| { /* read new data */ })?;
watcher.watch(&log_path, RecursiveMode::NonRecursive)?;
```

## External Death Detection

While running, detect unexpected process death:

- Poll `kill(pid, None)` every 2-5 seconds (simple, portable)
- On Linux: `pidfd_open()` + `poll()` for instant notification (zero-cost when alive)
- On unexpected death: check dmesg for OOM, mark "stopped externally" in UI

## Optional: Persistent Supervisor (Phase 2)

For production, extract a tmux-like supervisor:

```
┌──────────────┐         ┌─────────────────┐         ┌──────────┐
│   ehash-gui  │◄──UDS──►│ehash-supervisor  │──fork──►│ daemons  │
│   (transient)│         │  (persistent)    │         └──────────┘
└──────────────┘         └─────────────────┘
```

- Supervisor is long-lived, detached from terminal
- Exposes Unix domain socket for control
- GUI auto-launches supervisor if not running
- On GUI crash: supervisor keeps running, daemons untouched

This is the PM2 "God daemon" + tmux server pattern. Not needed for MVP — file-based reconnection works first.

## Phased Implementation

1. **MVP**: Logs to files, remove kill_on_drop, persist PIDs, validate on startup, tail files
2. **v2**: Extract supervisor with UDS RPC
3. **v3**: For remote, Iroh-embedded daemons serve as their own "supervisor" — GUI connects over QUIC

## See Also

- [[egui-daemon-dashboard-architecture]] -- GUI structure
- [[rust-process-supervision]] -- the supervision state machine that feeds reconnection
- [[json-state-persistence]] -- state file format
- [[remote-connectivity-options]] -- Iroh connection IS liveness proof for remote daemons
