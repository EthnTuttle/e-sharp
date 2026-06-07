---
title: "systemd services: writing, managing, troubleshooting (pitfalls checklist)"
source: "https://linuxblog.io/systemd-writing-managing-troubleshooting/"
type: articles
ingested: 2026-05-27
tags: [systemd, pitfalls, sigterm, graceful-shutdown, restart, resource-limits, contrarian]
summary: "Practitioner guide that doubles as a pitfalls checklist for running a stateful daemon under systemd: no-root, SIGTERM handling, crash-loop control, resource limits, and correct Type=."
credibility: medium
---

# systemd services — pitfalls checklist

Hits the contrarian checklist for a stateful money daemon in one concrete place.

## Key findings

- **Don't run as root:** set `User=`/`Group=`; test `ExecStart` as that user (exit 217/USER = user missing).
- **Graceful shutdown / SIGTERM:** default `KillSignal=SIGTERM`, but set it explicitly; raise `TimeoutStopSec=` if the mint must flush the DB / close connections before SIGKILL. The daemon must actually **catch SIGTERM** to finish in-flight work — critical mid-transaction.
- **Shell-wrapper trap:** wrappers swallow signals (`systemctl stop` hits the shell, not the binary) — use `exec` on the final command or skip wrappers. A real pitfall for Nix-launched services.
- **Restart/crash-loop control:** `Restart=on-failure` + `RestartSec=5` (no delay = hammering on panic) + `StartLimitBurst=3`/`StartLimitIntervalSec=60` — addresses panics taking down the process.
- **Resource limits:** `LimitNOFILE=65536`, `MemoryMax=`, `CPUQuota=` to prevent OOM kills on the stateful service.
- **Sandboxing:** `NoNewPrivileges`, `PrivateTmp`, `ProtectSystem=strict` (+ `ReadWritePaths=` for the data dir — key for a stateful service), `ProtectHome`, `RestrictAddressFamilies`, `SystemCallFilter=@system-service`. Verify with `systemd-analyze verify`.
- **`Type=` selection:** `simple`/`exec` for foreground, `forking` (+`PIDFile=`) only if it daemonizes, `notify` (sd_notify) most reliable for readiness. Wrong `Type` makes systemd misjudge the process state.

## Relevance to e#

Directly enumerates what to get right for `ehash-mint`: catch SIGTERM (flush SQLite + LDK before exit), use `exec` if launched via a Nix wrapper, control restart storms on panic, cap resources, and pick the right `Type=`. The "wrapper swallows signals" trap is especially relevant to Nix-built launchers.
