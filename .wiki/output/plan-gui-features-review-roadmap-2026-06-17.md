---
title: "Plan: Hashboard GUI Features — Comprehensive Review & Roadmap"
type: plan
format: roadmap
sources:
  - wiki/concepts/egui-daemon-dashboard-architecture.md
  - wiki/concepts/rust-process-supervision.md
  - wiki/concepts/multi-slot-orchestration.md
  - wiki/concepts/json-state-persistence.md
  - wiki/concepts/gui-reconnection-architecture.md
  - wiki/concepts/remote-connectivity-options.md
  - wiki/concepts/tranche-configuration-ui-patterns.md
  - wiki/topics/ehash-gui-daemon-manager.md
  - output/playbook-ehash-gui-daemon-manager-2026-06-02.md
  - output/plan-mainnet-hashboard-stack-orchestration-2026-06-13.md
  - output/spec-iroh-unified-connectivity-2026-06-07.md
  - output/plan-close-deployment-gaps-2026-06-16.md
generated: 2026-06-17
---

# Plan: Hashboard GUI Features — Comprehensive Review & Roadmap

> Generated from [e# repo wiki](.wiki/_index.md) (12 articles consulted)

## Executive Summary

Hashboard is a ~7,400-line egui desktop GUI managing ehash daemon stacks. As of today it has completed the original playbook Phases 1-2 plus significant parts of Phase 5, bypassed Phase 3 (SSH) in favor of Iroh tunneling, and implemented a systemd-based process management layer. This roadmap audits what's built, identifies gaps against wiki plans, and proposes the next phases focused on making the miner-side experience production-ready over Iroh.

## Current State Audit

### Implemented (from Playbook Phase 1: Local Single-Slot MVP)

| Feature | Status | Implementation |
|---------|--------|---------------|
| eframe skeleton + app struct | DONE | `app.rs` (330 lines) |
| Left panel service list w/ status dots | DONE | `ui/left_panel.rs` + `widgets/status_dot.rs` |
| Central panel log viewer | DONE | `ui/log_viewer.rs` (ring buffer, filter, export) |
| Worker-channel bridge (SlotCommand/SlotEvent) | DONE | `channels.rs` |
| JSON persistence (config + state) | DONE | `persistence/` module (config, state, recovery, watcher) |
| Tokio supervisor per slot | DONE | `supervisor/mod.rs` (925 lines) |
| Health checks (TCP port probe) | DONE | `supervisor/health.rs` |
| Process monitoring (CPU/RSS from /proc) | DONE | `supervisor/monitor.rs` |
| Config hot-reload (notify crate) | DONE | `persistence/watcher.rs` |

### Implemented (from Playbook Phase 2: Multi-Slot)

| Feature | Status | Implementation |
|---------|--------|---------------|
| Slot tabs in TopPanel | DONE | `ui/top_panel.rs` |
| Port allocation (17 per slot) | DONE | `portalloc` crate integration |
| Isolated data dirs per slot | DONE | `persistence/mod.rs` |
| Parallel slot supervisors | DONE | One tokio task per slot |
| Slot config UI | DONE | `ui/slot_config.rs` |

### Implemented (from Playbook Phase 5: Polish)

| Feature | Status | Implementation |
|---------|--------|---------------|
| Resource monitoring (CPU/RSS) | DONE | `/proc` polling every 5s |
| Auto-restart policies (configurable) | DONE | `supervisor/restart_policy.rs` |
| Hot-reload config | DONE | notify-based watcher |
| Log search/filter | DONE | Filter text input in log viewer |
| Export logs to file | DONE | Temp-file export button |

### Implemented (from Mainnet Orchestration Plan)

| Feature | Status | Implementation |
|---------|--------|---------------|
| Network-aware slot config (Regtest/Testnet/Signet/Mainnet) | DONE | `Network` enum in types.rs |
| External bitcoind RPC URL | DONE | `bitcoind_rpc_url` field, skips spawning |
| Sync-gated startup | DONE | `supervisor/sync_gate.rs` |
| No-blind-restart for wallet services | DONE | `RestartPolicy::RequireConfirmation` |
| Graceful shutdown (30s for wallet) | DONE | `stop_grace_period()` per service |
| Daemons survive GUI exit | DONE | `process_group(0)`, `kill_on_drop(false)` |
| Credential management via .env files | DONE | `supervisor/credentials.rs` |
| Restart-required UI banner | DONE | `central_panel.rs` restart modal |

### Implemented (Today's Session — 2026-06-17)

| Feature | Status | Implementation |
|---------|--------|---------------|
| Daemon HUD (per-service metrics card) | DONE | `ui/daemon_hud.rs` (log-parsed metrics) |
| Alpha software warnings | DONE | README, GUI/CLI/mint startup |
| systemd user unit management | DONE | `supervisor/systemd.rs` (315 lines) |
| journalctl-based log streaming | DONE | Rewritten `log_tailer.rs` |
| Iroh Tunnel as managed service | DONE | `IrohTunnel` ServiceId, `iroh-tunnel` binary |

### Not Implemented (from Playbook Phase 3: SSH Remote)

| Feature | Status | Notes |
|---------|--------|-------|
| openssh::Session transport | SKIPPED | Iroh tunnel replaces SSH for remote connectivity |
| SshExecutor | SKIPPED | Code stubs exist in `transport/ssh.rs` but unused |
| Connection profile UI | PARTIAL | `ui/connection_profile.rs` exists but unused |
| Credential keyring for SSH | NOT DONE | `keyring` is a dep but unused |

### Not Implemented (from Playbook Phase 4: Iroh Remote)

| Feature | Status | Notes |
|---------|--------|-------|
| Embedded Iroh endpoint in GUI | NOT DONE | GUI manages `iroh-tunnel` binary instead |
| DaemonService RPC via irpc | NOT DONE | Using TCP-bridge approach instead of RPC |
| ehash-agent binary on remote | NOT DONE | Remote runs JDC/mint natively; Iroh tunnel bridges |
| IrohExecutor | NOT DONE | Transport trait stubs exist in `transport/iroh.rs` |
| NAT traversal | DONE (via tunnel) | iroh-tunnel handles NAT via QUIC relay |
| NodeId connection UI | PARTIAL | `iroh_remote_node_id` in slot config |

### Not Implemented (from Playbook Phase 5: remaining Polish)

| Feature | Status | Notes |
|---------|--------|-------|
| egui_dock dockable layouts | NOT DONE | Feature-gated `dock` in Cargo.toml but unused |
| Tranche configuration UI | NOT DONE | Slider widget exists but never wired |

### Wallet/Forge View (Additional — not in original playbook)

| Feature | Status | Implementation |
|---------|--------|---------------|
| Wallet balance display | DONE | `wallet/` module, Forge view |
| Keyset lifecycle grid | DONE | Compact sub-tab |
| Melt form (cashout) | DONE | `wallet/melt.rs` |
| Node info view (LDK, channels, BOLT12) | DONE | Node sub-tab |
| LN channel management API | DONE | Connect/Open/Close/GetAddress commands |
| Refiner's Fire (ForgeState) | DONE | Extracted `refiner-fire` crate |

---

## Roadmap: Next Phases

### Phase A: Iroh HUD Live Metrics (estimated effort: 2-3 days)

**Goal**: Replace log-parsing in the daemon HUD with real metrics over Iroh RPC from the remote JDC/mint.

**Rationale**: The current HUD scrapes log text — fragile and limited. The remote JDC/mint already has Iroh endpoints. Wire the GUI's `IrohClient` to query `EhashTranslatorService::get_status()` and `EhashMintService` for live data.

**Tasks**:
- [ ] Implement `EhashMintService` RPC trait (active keysets, shares minted, keyset lifecycle states, SV2 connection count)
- [ ] Implement `EhashTranslatorService::get_status()` on the translator binary (connected miners, upstream status, share rate)
- [ ] Add an `IrohClient` to `EhashGui` that connects to the remote node (using `iroh_remote_node_id`)
- [ ] Poll status every 5s (same cadence as resource monitoring) and feed into `DaemonMetrics`
- [ ] Fall back to log parsing when Iroh connection unavailable
- [ ] Show Iroh connection status (latency, relay vs direct) in the tunnel HUD card

**Wiki grounding**: [spec-iroh-unified-connectivity](output/spec-iroh-unified-connectivity-2026-06-07.md) defines the RPC service traits. [remote-connectivity-options](wiki/concepts/remote-connectivity-options.md) designed the DaemonController interface.

### Phase B: Miner-Side Operational Dashboard (estimated effort: 3-4 days)

**Goal**: The Stack view becomes a proper operations dashboard for a miner connecting to a remote pool over Iroh.

**Tasks**:
- [ ] Add "Mining" top-level view (alongside Stack and Forge) showing aggregate miner-side metrics:
  - Hashrate (from translator/mujina logs or Iroh RPC)
  - Shares accepted/rejected over time (sparkline or rolling counter)
  - Upstream connection status (Iroh tunnel health)
  - Current difficulty target
- [ ] Add uptime tracking per service (show in HUD card)
- [ ] Show share submission rate as a live counter, not just a parsed number
- [ ] Wire in `SyncProgress` display for the tunnel's Iroh connection establishment phase
- [ ] Add a "quick start" workflow: configure remote node ID → start tunnel → start translator → start miner (one button)

**Wiki grounding**: [egui-daemon-dashboard-architecture](wiki/concepts/egui-daemon-dashboard-architecture.md) layout pattern. [plan-close-deployment-gaps](output/plan-close-deployment-gaps-2026-06-16.md) identified "GUI as miner-side HUD" as a deployment gap.

### Phase C: Slot Profiles for Miner vs Operator (estimated effort: 1-2 days)

**Goal**: Preconfigured slot templates that match the two deployment modes.

**Tasks**:
- [ ] Add slot template presets: "Miner (remote pool)" and "Operator (full stack)"
- [ ] Miner template: enables only IrohTunnel + Translator + Mujina, prompts for remote node ID
- [ ] Operator template: enables the full stack (bitcoind through mujina)
- [ ] Template selection on first-run or new slot creation
- [ ] Auto-hide irrelevant services from left panel based on template (don't show Pool/JDS/JDC/Mint for miner mode)

**Wiki grounding**: [multi-slot-orchestration](wiki/concepts/multi-slot-orchestration.md) slot isolation model.

### Phase D: Tranche Configuration UI (estimated effort: 3-4 days)

**Goal**: Wire the researched two-mode tranche configuration into the Forge view.

**Tasks**:
- [ ] Implement tranche wizard (guided setup for first config): how many tranches, difficulty bands, payout multipliers
- [ ] Implement tranche table+panel (management mode): edit existing config, reorder, adjust boundaries
- [ ] Wire to the real `/v1/tranches` API endpoint (once the mint exposes it — see [plan-tranche-config-endpoint](output/plan-tranche-config-endpoint-2026-06-13.md))
- [ ] Show tranche assignment in the keyset lifecycle display (which tranche each keyset belongs to)
- [ ] Add difficulty band visualization (color-coded bar or chart)

**Wiki grounding**: [tranche-configuration-ui-patterns](wiki/concepts/tranche-configuration-ui-patterns.md) and [playbook-tranche-config-ui](output/playbook-tranche-config-ui-2026-06-06.md) provide the full UX spec.

### Phase E: Connection Pairing UX (estimated effort: 2-3 days)

**Goal**: Replace raw node ID pasting with QR-code-based pairing for the Iroh tunnel.

**Tasks**:
- [ ] Generate a connection ticket (node_id + relay hints) on the remote (JDC/mint) side
- [ ] Display as QR code in the remote's UI or CLI output
- [ ] Add QR scanner or paste-ticket input in the GUI's slot config
- [ ] Implement admission token flow: first connection uses a pair token, then allowlisted
- [ ] Show pairing status and peer identity after successful handshake
- [ ] Store paired remote identity persistently (don't re-pair on restart)

**Wiki grounding**: [spec-iroh-unified-connectivity](output/spec-iroh-unified-connectivity-2026-06-07.md) Section 5: Admission & Pairing.

### Phase F: Observability & Alerting (estimated effort: 2-3 days)

**Goal**: Surface critical operational alerts without requiring the operator to watch logs.

**Tasks**:
- [ ] Desktop notifications (via `notify-rust`) for: service crash, tunnel disconnect, share rejection spike
- [ ] System tray icon with status summary (green/yellow/red)
- [ ] Historical metrics buffer (last hour of hashrate/shares) for sparkline display
- [ ] Optional webhook/HTTP POST for alerts (for headless monitoring)
- [ ] Integrate with the Iroh RPC health checks — alert on remote unreachable

**Wiki grounding**: [observability-and-logging](wiki/concepts/observability-and-logging.md) tracing + alerting patterns.

---

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Log parsing breaks on daemon output format changes | Today's session | Phase A replaces with Iroh RPC; log parsing becomes fallback only |
| systemd --user unavailable (macOS, containers) | Today's migration | Keep `process.rs` as fallback; detect at runtime |
| Iroh relay latency spikes | [spec-iroh-unified-connectivity](output/spec-iroh-unified-connectivity-2026-06-07.md) | Show relay vs direct status in HUD; holepunch upgrades automatically |
| Tunnel single point of failure | Architecture | Show clear "tunnel down" state; auto-reconnect in iroh-tunnel binary |
| Tranche API not yet implemented in mint | [plan-tranche-config-endpoint](output/plan-tranche-config-endpoint-2026-06-13.md) | Phase D blocked until mint endpoint ships; can mock for UI dev |

## Priority Recommendation

For a miner connecting over Iroh to a remote JDC/mint (your immediate use case):

1. **Phase C** first (10 minutes of config, big UX win — hide irrelevant services)
2. **Phase B** next (makes the GUI actually useful as a miner dashboard)
3. **Phase A** when the remote mint has Iroh RPC wired (live metrics)
4. **Phase E** for onboarding additional miners (QR pairing)
5. **Phase D** and **F** are operator-side features, lower priority for miner mode

## Sources Consulted

- [egui Daemon Dashboard Architecture](wiki/concepts/egui-daemon-dashboard-architecture.md) — app structure, worker-channel, layout
- [ehash-gui Daemon Manager](wiki/topics/ehash-gui-daemon-manager.md) — topic overview, 5-phase roadmap
- [Playbook: GUI Daemon Manager](output/playbook-ehash-gui-daemon-manager-2026-06-02.md) — original implementation plan
- [Plan: Mainnet Hashboard Orchestration](output/plan-mainnet-hashboard-stack-orchestration-2026-06-13.md) — mainnet safety features
- [Spec: Iroh Unified Connectivity](output/spec-iroh-unified-connectivity-2026-06-07.md) — Iroh architecture, ALPN, pairing
- [Plan: Close Deployment Gaps](output/plan-close-deployment-gaps-2026-06-16.md) — recent keystone features
- [Tranche Configuration UI Patterns](wiki/concepts/tranche-configuration-ui-patterns.md) — two-mode UX spec
- [Remote Connectivity Options](wiki/concepts/remote-connectivity-options.md) — SSH vs Iroh trade-offs
- [Multi-Slot Orchestration](wiki/concepts/multi-slot-orchestration.md) — port allocation, templates
- [GUI Reconnection Architecture](wiki/concepts/gui-reconnection-architecture.md) — daemons survive GUI
- [Rust Process Supervision](wiki/concepts/rust-process-supervision.md) — state machine, shutdown
- [JSON State Persistence](wiki/concepts/json-state-persistence.md) — atomic writes, recovery
