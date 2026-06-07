---
title: "systemd Units & Hardening for the e# Daemons"
category: concept
sources:
  - raw/articles/2026-05-27-systemd-exec-sandboxing-directives.md
  - raw/articles/2026-05-27-redhat-systemd-hardening-analyze-security.md
  - raw/articles/2026-05-27-systemd-daemon-pitfalls.md
created: 2026-05-27
updated: 2026-05-27
tags: [systemd, hardening, sandboxing, service-management, statedirectory, dynamicuser, sigterm]
aliases: [systemd hardening, ehash systemd unit, service sandboxing]
confidence: high
volatility: warm
verified: 2026-05-27
summary: "How to run ehash-mint and companion daemons as hardened systemd services: StateDirectory for the SQLite DB, DynamicUser + ProtectSystem sandboxing measured with systemd-analyze security, plus the SIGTERM/crash-loop/Type= pitfalls a money daemon must avoid."
---

# systemd Units & Hardening for the e# Daemons

> systemd is the default supervisor for long-lived Linux daemons. For e# it provides auto-restart, dependency ordering (mint `After=bitcoind`), persistent writable state, and a strong sandbox — but a stateful money daemon hits specific traps (signal handling, crash loops, the StateDirectory/DynamicUser interaction) that must be handled deliberately.

## Unit fundamentals for a stateful daemon

- **`Type=`**: use `simple`/`exec` for a foreground daemon, or `notify` (sd_notify) for the most reliable readiness signalling. The wrong `Type=` (e.g. `forking` on a non-forking binary) makes systemd misjudge whether the process is alive.
- **Restart policy**: `Restart=on-failure` + `RestartSec=5` (a zero delay lets a panicking mint hammer the host) + `StartLimitBurst=3`/`StartLimitIntervalSec=60` to stop crash-loops.
- **Ordering**: `After=bitcoind.service` `Requires=bitcoind.service` so the mint starts after its RPC dependency. For true "wait until healthy" semantics, prefer a container health gate (see [[container-orchestration-options|Container Orchestration Options]] ([Container Orchestration Options](../concepts/container-orchestration-options.md))).
- **Config & secrets**: `EnvironmentFile=` carries the mint's `EHASH_MINT__*` overrides; deliver secrets via `LoadCredential=` or a sops-decrypted path (see [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md))).

## Persistent state under a sandbox: the linchpin

The key directive is **`StateDirectory=ehash-mint`**, which creates `/var/lib/ehash-mint` owned by the service user, exposed as `$STATE_DIRECTORY`, and — critically — **stays writable even under `ProtectSystem=strict` and even with `DynamicUser=yes`**. This resolves the otherwise-fatal conflict between an ephemeral dynamic UID and persistent on-disk data (the SQLite keyset DB and LDK channel data). Without it, aggressive hardening breaks persistence.

## The hardening directive set

Apply hardening as a drop-in (`systemctl edit` → `/etc/systemd/system/ehash-mint.service.d/security.conf`) so local hardening stays separate from the base unit:

```
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
SystemCallFilter=@system-service
SystemCallErrorNumber=EPERM
MemoryDenyWriteExecute=yes
ReadWritePaths=/var/lib/ehash-mint
```

`RestrictAddressFamilies` must allow the families the mint binds (TCP :34266, :8092, LDK :9735). `MemoryDenyWriteExecute=yes` is free for a non-JIT Rust binary. `DynamicUser=yes` implicitly turns on several of these. Measure the result with **`systemd-analyze security ehash-mint`** (UNSAFE → MEDIUM → SECURE) and iterate; verify syntax with `systemd-analyze verify`.

## Money-daemon pitfalls

- **Never run as root** — set `User=`/`Group=` (or `DynamicUser=yes`).
- **Catch SIGTERM**: the mint must flush the SQLite DB and close LDK channels cleanly before SIGKILL. Set `KillSignal=SIGTERM` explicitly and raise `TimeoutStopSec=` to allow the flush. The daemon's code must actually handle the signal.
- **Avoid shell-wrapper signal-swallowing**: if launched via a wrapper (common with Nix), `systemctl stop` hits the shell, not the binary — use `exec` on the final command. This is a real trap for Nix-built launchers.
- **Cap resources**: `LimitNOFILE=65536`, `MemoryMax=`, `CPUQuota=` to avoid OOM kills of a stateful service.

## See Also

- [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md)) — delivering secrets into the unit via LoadCredential/EnvironmentFile
- [[nixos-deployment|NixOS Deployment]] ([NixOS Deployment](../concepts/nixos-deployment.md)) — generating this unit declaratively from the flake
- [[container-orchestration-options|Container Orchestration Options]] ([Container Orchestration Options](../concepts/container-orchestration-options.md)) — Quadlet runs containers as systemd units with health gating
- [[bitcoin-lightning-mint-operations|Bitcoin/Lightning/Mint Operations]] ([Bitcoin/Lightning/Mint Operations](../concepts/bitcoin-lightning-mint-operations.md)) — the bitcoind unit the mint depends on
- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md))

## Sources

- [systemd.exec(5)](../../raw/articles/2026-05-27-systemd-exec-sandboxing-directives.md) — StateDirectory/DynamicUser/ProtectSystem semantics
- [Mastering systemd (Red Hat)](../../raw/articles/2026-05-27-redhat-systemd-hardening-analyze-security.md) — hardening directive block + systemd-analyze security loop
- [systemd services pitfalls checklist](../../raw/articles/2026-05-27-systemd-daemon-pitfalls.md) — SIGTERM, crash-loops, resource limits, Type= selection
