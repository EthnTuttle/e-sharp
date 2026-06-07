---
title: "Remote Connectivity: SSH vs Iroh"
type: concept
tags: [ssh, iroh, remote, networking, p2p, quic]
created: 2026-06-02
updated: 2026-06-02
confidence: high
sources:
  - 2026-06-02-rust-ssh-crates-comparison
  - 2026-06-02-iroh-p2p-networking-for-remote-control
---

# Remote Connectivity: SSH vs Iroh

Two approaches for connecting the egui controller to remote ehash daemon hosts.

## Option A: SSH (openssh crate)

The simplest path when machines are already SSH-accessible:

- `openssh::Session::connect(destination, KnownHosts::Strict).await`
- Reuses system `~/.ssh/config`, agent forwarding, existing keys -- zero auth code
- `ControlMaster` multiplexing: one auth handshake, many concurrent commands
- `session.command("ehash-mint").arg("--config").arg(path).spawn().await` returns `RemoteChild`
- `RemoteChild` provides `ChildStdout`/`ChildStderr` as async Tokio streams (real-time logs)
- **Limitation**: dropping `Child` doesn't kill remote process -- must track PIDs and `session.command("kill").arg(pid)`

**When to use**: Target machines have SSH configured, are reachable on known IPs/ports, and you want zero new dependencies on the remote side.

## Option B: Iroh (iroh + irpc crates)

P2P connectivity without port forwarding:

- `Endpoint::bind().await` on both controller and daemon host
- Connect by `NodeId` (ed25519 public key) -- no IP/port needed
- NAT traversal: automatic hole-punching, relay fallback (relays can't decrypt)
- `irpc` provides typed RPC: define `DaemonService` with start/stop/status/stream-logs operations
- Transport transparency: same `Client<DaemonService>` works in-process and over QUIC

**When to use**: Machines behind NATs without port forwarding, you want mutual crypto auth without SSH key management, or you want typed RPC instead of raw exec.

## Comparison

| Dimension | SSH (openssh) | Iroh |
|-----------|---------------|------|
| NAT traversal | Needs port forwarding | Built-in (hole punch + relay) |
| Auth | System SSH keys/agent | NodeId mutual auth |
| RPC model | Raw command exec (stdin/stdout) | Typed services via irpc |
| Remote agent needed | No (sshd exists) | Yes (iroh endpoint on host) |
| Maturity | Decades | v1.0-rc.1 (May 2026) |
| Reconnection | ControlMaster + resume | Automatic path migration |
| Deps on remote | sshd (always there) | Must deploy ehash-agent binary |

## Recommended Architecture: Both

```rust
enum Transport {
    Local,
    Ssh { session: openssh::Session },
    Iroh { conn: iroh::Connection, client: irpc::Client<DaemonService> },
}

trait DaemonController: Send + Sync {
    async fn start_service(&self, service: ServiceId) -> Result<()>;
    async fn stop_service(&self, service: ServiceId) -> Result<()>;
    async fn stream_logs(&self, service: ServiceId) -> Result<LogStream>;
    async fn health_check(&self, service: ServiceId) -> Result<ServiceState>;
}
```

- **Local**: Direct `tokio::process::Command` (existing ehash-dev pattern)
- **SSH**: For known-IP servers (production VPS, home lab with port forwarding)
- **Iroh**: For NAT'd machines (home miners, laptops, dynamic IPs)

The GUI's slot configuration stores which transport to use per slot. Connection profiles in `config.json` with secrets in OS keyring.

## Iroh Endpoint Placement: Embedded (Recommended)

Iroh is designed as an **embedded library** (one Endpoint per process). A standalone agent is against the framework's design intent. Each daemon gets its own Endpoint:

```rust
// Inside ehash-mint startup:
let key = load_or_generate_iroh_key(&config_dir)?;
let ep = Endpoint::bind(presets::N0).secret_key(key).await?;
tracing::info!("Iroh NodeId: {}", ep.node_id());

let router = irpc::Router::new()
    .route::<GetStatus>(handle_status)
    .route::<StreamLogs>(handle_logs)       // server-streaming RPC
    .route::<UpdateConfig>(handle_config);

while let Some(conn) = ep.accept().await {
    // verify controller's NodeId against allowlist
    tokio::spawn(router.serve(conn));
}
```

Why embedded, not a standalone agent:
- Iroh docs: "recommended to only create a single instance per application"
- 2 UDP sockets + minimal crypto state per endpoint -- negligible on mining hardware
- Fine-grained identity: one NodeId per service = per-service ACLs
- Failure isolation: mint endpoint dying doesn't affect JDC management
- No IPC layer needed between agent and daemons
- Consistent with existing per-service Noise keys in Sv2

The GUI connects directly to each daemon's NodeId. For lifecycle management (start/stop a dead daemon), the GUI falls back to SSH or a lightweight supervisor -- but status/config/logs go direct over Iroh.

## See Also

- [[egui-daemon-dashboard-architecture]] -- GUI structure that uses these transports
- [[json-state-persistence]] -- connection profile storage
- [[multi-slot-orchestration]] -- each slot has its own transport config
- [[gui-reconnection-architecture]] -- how the GUI reconnects after restart
