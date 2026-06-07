---
title: "systemd.exec(5) — execution environment & sandboxing directives"
source: "https://man7.org/linux/man-pages/man5/systemd.exec.5.html"
type: articles
ingested: 2026-05-27
tags: [systemd, sandboxing, hardening, statedirectory, dynamicuser, service-management]
summary: "Official systemd man page covering StateDirectory, DynamicUser, ProtectSystem, RestrictAddressFamilies and the rest of the sandboxing surface. The StateDirectory/DynamicUser interaction is the linchpin for hardening a stateful daemon."
credibility: high
---

# systemd.exec(5) — execution environment & sandboxing

Authoritative reference for every sandboxing directive plus the interactions that matter for a stateful daemon.

## Key findings

- `StateDirectory=` creates a lifecycle-bound dir under `/var/lib/<name>` that **persists across restarts**, owned by `User=`/`Group=`, exposed as `$STATE_DIRECTORY`. It **stays writable under `ProtectSystem=strict`** and even with `DynamicUser=yes` — resolving the otherwise-fatal conflict between DynamicUser's unpredictable UID and persistent on-disk data. This is the canonical home for the mint's SQLite DB.
- `DynamicUser=yes` allocates an ephemeral UID/GID at start, released on stop. It **implicitly enables** `NoNewPrivileges`, `RestrictSUIDSGID`, `ProtectSystem=strict`, `ProtectHome=read-only`, and `RemoveIPC`.
- `ProtectSystem=` modes: `yes` (/usr + boot RO), `full` (adds /etc RO), `strict` (entire FS RO except /dev, /proc, /sys). Writable exceptions via `ReadWritePaths=` or `*Directory=` directives.
- `RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX` limits socket families — relevant since the mint binds TCP :34266, :8092 (and LDK :9735).
- `MemoryDenyWriteExecute=` blocks W+X memory (no penalty for non-JIT Rust binaries). `EnvironmentFile=` loads env vars from a file — maps directly to the `EHASH_MINT__` override scheme.

## Relevance to e#

The `StateDirectory=ehash-mint` + `DynamicUser=yes` + `ProtectSystem=strict` combination lets e# run the mint with strong isolation while keeping its SQLite DB and LDK data persistent and writable. `EnvironmentFile=` is the natural carrier for `EHASH_MINT__*` overrides and secrets.
