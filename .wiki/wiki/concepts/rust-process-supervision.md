---
title: "Rust Process Supervision for Daemon Management"
type: concept
tags: [process-management, supervision, signals, tokio, rust]
created: 2026-06-02
updated: 2026-06-02
confidence: high
sources:
  - 2026-06-02-rust-process-supervision-patterns
  - 2026-06-02-egui-daemon-manager-prior-art
---

# Rust Process Supervision for Daemon Management

Patterns for spawning, monitoring, and controlling groups of child processes from a Rust GUI.

## Process Spawning: process-wrap

The `process-wrap` crate (successor to `command-group`) provides composable wrappers:

```rust
use process_wrap::tokio::*;

let mut cmd = TokioCommand::new("ehash-mint");
cmd.arg("--config").arg(&config_path);
cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

let child = cmd
    .wrap(ProcessGroup::leader())  // new process group
    .wrap(KillOnDrop)              // SIGKILL on handle drop
    .spawn()?;
```

- `ProcessGroup::leader()`: spawn as group leader, enables `killpg()` for tree shutdown
- `KillOnDrop`: safety net preventing orphan daemons if GUI crashes
- `ProcessSession`: detach from terminal
- Wrappers compose via chained `.wrap()` calls

## Supervision State Machine

Inspired by `watchexec-supervisor`'s Job pattern:

```rust
enum ServiceState {
    Stopped,
    Starting,      // spawned, waiting for health check
    Running,       // health check passed
    Stopping,      // SIGTERM sent, grace timer active
    Failed(String), // exited unexpectedly
}
```

Transitions:
- `Stopped -> Starting`: spawn process, begin health polling
- `Starting -> Running`: health check passes (port open, HTTP 200, etc.)
- `Starting -> Failed`: health check timeout or process exits
- `Running -> Stopping`: user clicks stop, send SIGTERM
- `Stopping -> Stopped`: process exits within grace period
- `Stopping -> Stopped (forced)`: grace period expires, send SIGKILL
- `Running -> Failed`: unexpected exit detected

## Graceful Shutdown

```rust
async fn stop_service(child: &mut ManagedChild, grace: Duration) -> Result<()> {
    child.signal(Signal::SIGTERM)?;
    match tokio::time::timeout(grace, child.wait()).await {
        Ok(_) => Ok(()),  // exited cleanly
        Err(_) => {
            child.kill()?;  // force kill after grace period
            child.wait().await?;
            Ok(())
        }
    }
}
```

Shutdown ordering for ehash stack (reverse of startup):
1. mujina (miner) -- stop submitting shares
2. translator -- stop accepting connections
3. jdc -- stop reporting shares
4. ehash-mint -- flush pending state
5. pool/jds -- stop accepting work
6. lnd/cln -- close channels gracefully
7. bitcoind -- last (other services depend on it)

## Log Streaming to GUI

```rust
// In supervisor task:
let stdout = child.stdout.take().unwrap();
let reader = BufReader::new(stdout);
let mut lines = reader.lines();

while let Some(line) = lines.next_line().await? {
    let _ = event_tx.send(SlotEvent::LogLine {
        slot, service, line,
    });
    ctx.request_repaint();
}
```

GUI side: ring buffer (`VecDeque<String>`) with capacity cap (e.g., 1000 lines) per service. `ScrollArea::vertical().stick_to_bottom()` for auto-scroll.

## Health Check Patterns

```rust
async fn check_health(service: &ServiceId, port: u16) -> bool {
    match service {
        ServiceId::Bitcoind => poll_rpc(port, "getblockchaininfo").await,
        ServiceId::EhashMint => poll_http(port, "/v1/info").await,
        ServiceId::Pool | ServiceId::Jdc | ServiceId::Translator =>
            poll_tcp(port).await,
        ServiceId::Mujina => true,  // fire-and-forget
    }
}
```

Exponential backoff: 50ms initial, 1s max, 60s total timeout (fedimint pattern).

## See Also

- [[egui-daemon-dashboard-architecture]] -- how the supervisor feeds the GUI
- [[multi-slot-orchestration]] -- multiple supervisor instances per slot
- [[remote-connectivity-options]] -- supervisor runs locally or delegates to remote executor
