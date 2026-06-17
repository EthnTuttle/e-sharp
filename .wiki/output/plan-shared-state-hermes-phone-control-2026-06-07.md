---
title: "Plan: Shared State Layer — GUI + Hermes Phone Control + Health Cron"
type: plan
format: roadmap
sources:
  - wiki/concepts/json-state-persistence.md
  - wiki/concepts/gui-reconnection-architecture.md
  - wiki/concepts/multi-slot-orchestration.md
  - wiki/concepts/egui-daemon-dashboard-architecture.md
  - wiki/concepts/systemd-units-and-hardening.md
  - wiki/concepts/observability-and-logging.md
generated: 2026-06-07
---

# Plan: Shared State Layer — GUI + Hermes Phone Control + Health Cron

> Generated from [e# repo wiki](/home/ethan/code/e-sharp/.wiki) (6 articles consulted directly, 2 supporting)

## Executive Summary

Add a coordination protocol between the egui desktop GUI and Hermes (phone-controlled agent) so both can monitor and manage ehash daemons without conflicting. The GUI remains the primary operator and state writer; Hermes reads the shared state file, executes systemctl commands, tails logs, and reports health. A Hermes cron job sends periodic digests over WhiteNoise when services degrade.

## Architecture Decisions

### Decision 1: State file as coordination bus (not IPC socket)

**Context**: The wiki's [gui-reconnection-architecture](../wiki/concepts/gui-reconnection-architecture.md) establishes that the GUI is a client, not the process owner. The [json-state-persistence](../wiki/concepts/json-state-persistence.md) article already defines the file layout and atomic-write pattern.

**Options**:
- A) Shared JSON state file (existing pattern) + advisory file lock
- B) Unix domain socket RPC between GUI and Hermes
- C) SQLite with WAL mode for concurrent readers

**Decision**: Option A — extend the existing `state.json` with a writer-identity field and use `flock()` for write serialization. Hermes is a read-mostly client that occasionally writes (e.g., marking a restart it performed). SQLite adds a dependency for what's <10 services; UDS requires a persistent daemon bridge.

**Consequences**: Both clients must tolerate reading mid-write (atomic rename already handles this per the wiki). No new runtime dependency.

### Decision 2: Hermes as read-mostly assistant, GUI wins conflicts

**Context**: Hermes runs sandboxed, ephemeral sessions (one per phone message). The GUI polls continuously.

**Decision**: GUI holds a write lock while updating. Hermes acquires a shared read lock when reading, and an exclusive write lock only for the narrow window when recording its own actions (restart timestamps, health annotations). If lock acquisition fails after 2s, Hermes reports "GUI is busy" rather than blocking.

**Consequences**: No deadlocks. Hermes can always read (atomic rename means it sees a consistent snapshot). Write conflicts are near-impossible at human-message cadence.

### Decision 3: systemctl --user as the single control plane

**Context**: [systemd-units-and-hardening](../wiki/concepts/systemd-units-and-hardening.md) documents the unit ordering, restart policy, and StateDirectory patterns already in use.

**Decision**: Both GUI and Hermes issue `systemctl --user start/stop/restart` commands. Neither manipulates processes directly. The state file records *observed* state, not *desired* state — truth comes from systemd.

**Consequences**: Hermes doesn't need process spawning privileges. Nono sandbox only needs D-Bus access (already available as shown in testing).

### Decision 4: Per-service log files with known paths

**Context**: [gui-reconnection-architecture](../wiki/concepts/gui-reconnection-architecture.md) mandates "logs to files, never pipes." [observability-and-logging](../wiki/concepts/observability-and-logging.md) documents JSON-to-stdout captured by journald.

**Decision**: Each service logs to `~/.local/state/ehash-gui/slot-{N}/logs/{service}.log`. Hermes reads these directly (tail last N lines). Journald is the fallback (`journalctl --user -u ehash-{service} -n 20`).

**Consequences**: Nono profile needs read access to the state directory for log tailing.

---

## Shared State Schema (v2)

Extends the existing schema from [json-state-persistence](../wiki/concepts/json-state-persistence.md):

```json
{
  "version": 2,
  "writer": {
    "identity": "ehash-gui",
    "pid": 12345,
    "updated_at": "2026-06-07T10:00:00Z"
  },
  "slots": [
    {
      "id": 0,
      "name": "local-dev",
      "status": "running",
      "services": {
        "bitcoind": {
          "unit": "ehash-bitcoind@0.service",
          "state": "running",
          "pid": 12345,
          "port": 10000,
          "started_at": "2026-06-07T08:00:00Z",
          "last_health_check": "2026-06-07T10:00:00Z",
          "health": "healthy",
          "log_path": "/home/ethan/.local/state/ehash-gui/slot-0/logs/bitcoind.log"
        },
        "ehash-mint": {
          "unit": "ehash-mint@0.service",
          "state": "running",
          "pid": 12350,
          "port": 10009,
          "started_at": "2026-06-07T08:00:05Z",
          "last_health_check": "2026-06-07T10:00:00Z",
          "health": "healthy",
          "log_path": "/home/ethan/.local/state/ehash-gui/slot-0/logs/ehash-mint.log"
        }
      },
      "port_base": 10000,
      "data_dir": "/home/ethan/.local/state/ehash-gui/slot-0"
    }
  ],
  "last_active_slot": 0,
  "hermes_annotations": {
    "last_health_check": "2026-06-07T09:55:00Z",
    "last_restart": {
      "service": "jdc",
      "slot": 0,
      "at": "2026-06-07T09:30:00Z",
      "reason": "phone command"
    }
  }
}
```

Key additions from v1:
- `writer` block: who last wrote the file and when
- `health` field per service: "healthy" | "degraded" | "dead" | "unknown"
- `unit` field: exact systemd unit name for direct control
- `log_path` field: absolute path for direct tail access
- `hermes_annotations`: section written only by Hermes, never by GUI (avoids conflicts)

---

## Implementation Phases

### Phase 1: State file v2 + nono profile (effort: 1 day)

**Goal**: Extend the existing state file schema and grant Hermes read access.

**Tasks**:
- [ ] Bump state.json version to 2, add `writer`, `health`, `unit`, `log_path` fields to GUI's state persistence
- [ ] Add `hermes_annotations` section (GUI preserves it across writes via `#[serde(default)]`)
- [ ] Update nono profile to add read access to `~/.local/state/ehash-gui/` and `~/.config/ehash-gui/`
- [ ] Add `~/.local/state/ehash-gui/` to nono `allow` (not just `read`) for the annotations write

**Nono profile changes** (`~/.config/nono/profiles/hermes-agentnoise.json`):
```json
{
  "filesystem": {
    "allow": [
      "/home/ethan/.hermes",
      "/home/ethan/.local/state/ehash-gui",
      "/tmp"
    ],
    "read": [
      "/home/ethan/.config/ehash-gui",
      "/home/ethan/.local/bin",
      "/home/ethan/.config/nono"
    ]
  }
}
```

**Validation**: Run `bondage exec hermes-agentnoise -- chat -q "read ~/.local/state/ehash-gui/state.json"` and confirm file contents visible.

**Wiki grounding**: Atomic write pattern from [json-state-persistence](../wiki/concepts/json-state-persistence.md); schema evolution via `#[serde(default)]`.

### Phase 2: Hermes ehash-ops skill (effort: 1-2 days)

**Goal**: Create a Hermes skill that knows how to interpret state.json and manage services.

**Tasks**:
- [ ] Create `~/.hermes/skills/ehash-ops/SKILL.md` with:
  - State file path and schema reference
  - Service management commands (systemctl patterns)
  - Log tailing patterns (journalctl + direct file tail)
  - Response formatting rules (compact for phone)
- [ ] Define command patterns the skill teaches Hermes:
  - `status` → read state.json, enrich with live `systemctl is-active` checks
  - `restart <service>` → `systemctl --user restart ehash-<service>@<slot>`
  - `logs <service> [--tail N]` → `journalctl --user -u ehash-<service>@0 -n N --no-pager`
  - `health` → port probes + state file health fields
- [ ] Test skill loading: `hermes chat --skills ehash-ops -q "status"`

**Skill file** (`~/.hermes/skills/ehash-ops/SKILL.md`):
```markdown
# ehash-ops

Manage ehash mining stack daemons on this machine.

## State file
Read `/home/ethan/.local/state/ehash-gui/state.json` for current service state.
Config at `/home/ethan/.config/ehash-gui/config.json` for slot definitions.

## Services (slot 0, local-dev)
bitcoind, pool, jds, jdc, translator, ehash-mint, mujina

## Commands
- Status: `systemctl --user is-active ehash-{name}@0` for each service
- Restart: `systemctl --user restart ehash-{name}@0`
- Logs: `journalctl --user -u ehash-{name}@0 -n 20 --no-pager`
- Health: check port with `ss -tlnp | grep :{port}` or `curl localhost:{port}/health`

## Response format
Keep responses under 900 chars for phone display.
Status = one-line-per-service table: name | state | uptime
```

**Validation**: From phone, send `/hermes status` and get a formatted service table.

### Phase 3: Hermes health-check cron (effort: half day)

**Goal**: Periodic automated health checks that alert on degradation.

**Tasks**:
- [ ] Configure Hermes cron job via `hermes cron`:
  ```
  hermes cron create "ehash health" --every 30m \
    --skills ehash-ops \
    -q "Check all ehash services health. Only message me if something is degraded or down. If all healthy, stay silent."
  ```
- [ ] The cron uses the ehash-ops skill to read state + run systemctl checks
- [ ] Alert fires only on degradation (reduces noise)
- [ ] Delivered via Hermes gateway → agentnoise → WhiteNoise → phone

**Validation**: Stop a service (`systemctl --user stop ehash-mint@0`), wait for next cron tick, confirm phone receives alert.

### Phase 4: Agentnoise skill preload (effort: half day)

**Goal**: Auto-load ehash-ops skill when agentnoise invokes Hermes.

**Tasks**:
- [ ] Modify agentnoise's Hermes args to include `--skills ehash-ops`:
  ```rust
  args.extend([
      "chat".to_string(),
      "--quiet".to_string(),
      "--source".to_string(),
      "agentnoise".to_string(),
      "--toolsets".to_string(),
      "terminal,file,skills".to_string(),
      "--skills".to_string(),
      "ehash-ops".to_string(),
      "-q".to_string(),
      prompt,
  ]);
  ```
- [ ] Rebuild + restart agentnoise service

**Validation**: Phone commands work without manually specifying the skill.

---

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Stale state.json if GUI crashes mid-write | [json-state-persistence](../wiki/concepts/json-state-persistence.md) | Atomic rename already handles this — Hermes reads the last-good version |
| Hermes restarts a service GUI is about to restart | Concurrent operators | Advisory lock + `hermes_annotations.last_restart` timestamp. GUI checks annotation age before acting |
| Nono blocks journalctl D-Bus access | Landlock limitation | Already tested: D-Bus works inside nono sandbox. Fallback: direct log file tail |
| Hermes cron overwhelms with alerts | Noisy health checks | "Only alert on change" logic in the cron prompt. State file tracks last-known health for diff |
| PID recycling false-positive | [gui-reconnection-architecture](../wiki/concepts/gui-reconnection-architecture.md) | Both GUI and Hermes validate `/proc/{pid}/cmdline` matches expected binary |

## Open Questions

- **Slot selection**: Current setup assumes slot 0. If multiple slots are active, should phone commands default to a "primary" slot or require explicit `@slot-1`?
- **Hermes gateway vs CLI cron**: Hermes cron runs in a gateway mode. Does the agentnoise service conflict with a separate hermes gateway? May need to route cron through agentnoise's own scheduling instead.
- **Service unit naming**: Are services already deployed as `ehash-{name}@{slot}.service` or plain `ehash-{name}.service`? The skill needs exact unit names.

## Sources Consulted

- [json-state-persistence](../wiki/concepts/json-state-persistence.md) — state file schema, atomic writes, recovery
- [gui-reconnection-architecture](../wiki/concepts/gui-reconnection-architecture.md) — GUI-as-client, PID validation, log tailing
- [multi-slot-orchestration](../wiki/concepts/multi-slot-orchestration.md) — slot lifecycle states, dependency DAG
- [egui-daemon-dashboard-architecture](../wiki/concepts/egui-daemon-dashboard-architecture.md) — app structure
- [systemd-units-and-hardening](../wiki/concepts/systemd-units-and-hardening.md) — unit ordering, StateDirectory
- [observability-and-logging](../wiki/concepts/observability-and-logging.md) — JSON logs, journald capture
