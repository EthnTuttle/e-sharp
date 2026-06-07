---
title: "Rust Process Supervision Patterns for GUI Daemon Managers"
source: https://docs.rs/process-wrap + https://docs.rs/watchexec-supervisor + https://github.com/parasyte/egui-tokio-example
type: article
tags: [process-management, supervision, tokio, signals, rust, gui]
ingested: 2026-06-02
quality: 5
summary: "Process spawning (process-wrap), supervision state machines (watchexec-supervisor), signal handling (nix/killpg), and the local-vs-remote executor abstraction pattern."
---

# Rust Process Supervision Patterns for GUI Daemon Managers

## process-wrap (successor to command-group)

Composable wrappers for process spawning:
- `ProcessGroup::leader()` -- spawn as process group leader for tree-wide signals
- `ProcessSession` -- new session (detach from terminal)
- `ResetSigmask` -- clear inherited signal masks
- `KillOnDrop` -- SIGKILL on handle drop
- `CommandWrapper` trait with hooks: `pre_spawn()`, `post_spawn()`, `wrap_child()`
- Multiple wrappers compose via chained `.wrap()` calls
- Enables `killpg()` for signaling entire process trees

## watchexec-supervisor (Job-based supervision)

Production-grade process supervisor inspired by systemctl:
- **State machine**: `CommandState` enum: `Pending -> Running -> Finished`
- **Graceful shutdown**: `stop_with_signal(signal, grace)` -- sends signal, starts timer, force-kills on timeout
- **Restart policies**: `restart()`, `try_restart()`, `restart_with_signal()` with grace periods
- **Control queue**: Priority-based MPSC with `Control` messages and `Ticket` futures
- **Spawn hooks**: `set_spawn_hook(fn)` for pre-spawn customization (port assignment, env injection)
- Event loop: `tokio::select!` over process wait + control channel
- `Job` struct is cloneable handle to supervised tokio task

## Signal Handling (nix crate)

- `kill(pid, signal)` -- single process (already in ehash-dev)
- `killpg(pgid, signal)` -- entire process group (upgrade needed)
- Process groups prevent orphaned children when stopping daemon trees
- `tokio::process::Command` with `process_group(0)` isolates from terminal signals

## Local vs Remote Executor Abstraction

Inspired by openssh's `OverSsh` trait:

```rust
trait Executor: Send + Sync {
    async fn spawn(&self, cmd: Command) -> Result<ManagedChild>;
    async fn kill(&self, pid: u32) -> Result<()>;
    async fn is_alive(&self, pid: u32) -> bool;
}

struct LocalExecutor;  // wraps tokio::process::Command
struct SshExecutor { session: openssh::Session }  // wraps OverSsh
struct IrohExecutor { conn: iroh::Connection }  // wraps irpc client
```

## Log Streaming Architecture

1. `tokio::io::BufReader::lines()` on child stdout/stderr
2. Pipe through `tokio::sync::broadcast` channel (multiple subscribers)
3. Ring buffer (`VecDeque` with capacity cap) in GUI state per process
4. GUI polls with `try_recv()` each frame, appends to ring buffer
5. `ctx.request_repaint()` from background task on new data

## shared-child Crate

- Wraps `std::process::Child` in `Arc`-compatible `SharedChild`
- Enables concurrent `wait()`/`kill()` from multiple threads
- Uses POSIX `waitid()` to prevent PID reuse
- GUI pattern: worker thread monitors completion while main thread can trigger kill

## Recommended Architecture Layers

1. **Spawning**: `process-wrap` with `ProcessGroup::leader()` + `KillOnDrop`
2. **Supervision**: Job pattern from watchexec-supervisor (state machine + control queue + grace periods)
3. **Streaming**: broadcast channels + ring buffer per process
4. **GUI bridge**: `std::sync::mpsc` + `ctx.request_repaint()`
5. **Abstraction**: Executor trait for local/SSH/Iroh backends
6. **Shutdown**: Reverse startup order with per-service grace periods
