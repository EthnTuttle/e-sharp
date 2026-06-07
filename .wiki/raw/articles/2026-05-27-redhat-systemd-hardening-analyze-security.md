---
title: "Mastering systemd: securing and sandboxing services (Red Hat)"
source: "https://www.redhat.com/en/blog/mastering-systemd"
type: articles
ingested: 2026-05-27
tags: [systemd, hardening, systemd-analyze-security, sandboxing, drop-ins]
summary: "Red Hat's worked guide to systemd hardening: a copy-pasteable directive block plus the systemd-analyze security scoring workflow for iteratively tightening a service."
credibility: high
---

# Mastering systemd: securing and sandboxing services

Vendor-authoritative, with validated worked examples that turn the directive list into a pragmatic recipe.

## Key findings

- Copy-pasteable hardening block that moved a real service from UNSAFE to MEDIUM exposure: `ProtectSystem=strict`, `ProtectHome=yes`, `PrivateDevices=yes`, `ProtectKernelTunables/Modules/ControlGroups=yes`, `SystemCallFilter=@system-service`, `SystemCallErrorNumber=EPERM`, `NoNewPrivileges=yes`, `PrivateTmp=yes`.
- `systemd-analyze security <unit>` gives a weighted exposure score (UNSAFE → MEDIUM → SECURE), lists active protections per unit, and is the feedback loop for iteratively tightening a service.
- Apply hardening via **drop-ins** (`systemctl edit <unit>` → `/etc/systemd/system/<unit>.service.d/security.conf`) rather than editing the base unit — keeps vendor unit + local hardening separate.
- `SystemCallFilter=@system-service` is the recommended baseline allowlist; deny with `EPERM` rather than killing, for friendlier debugging. Use `auditd` to diagnose violations.
- These controls are independent of and complementary to SELinux (defense in depth). Test per use case (e.g. don't set `ProtectHome=yes` if the service legitimately reads home dirs).

## Relevance to e#

Provides the actual "lock it down and measure it" loop for `ehash-mint` and companion units: apply the directive block as a drop-in, then iterate against `systemd-analyze security`. Pair with `ReadWritePaths=`/`StateDirectory=` for the mint's writable DB path.
