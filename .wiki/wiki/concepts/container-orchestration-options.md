---
title: "Container Orchestration Options for the e# Stack"
category: concept
sources:
  - raw/articles/2026-05-27-podman-quadlet-systemd-units.md
  - raw/articles/2026-05-27-oneuptime-quadlet-vs-compose-vs-k8s.md
created: 2026-05-27
updated: 2026-05-27
tags: [orchestration, podman, quadlet, docker-compose, kubernetes, containers, health-checks]
aliases: [quadlet, docker compose ehash, kubernetes ehash]
confidence: medium
volatility: hot
verified: 2026-05-27
summary: "For a handful of stateful e# services on one or a few hosts, native systemd or Podman Quadlet are the right tier; Kubernetes is over-provisioned. Quadlet gives container packaging with systemd-native dependency ordering and health-gated startup."
---

# Container Orchestration Options for the e# Stack

> e# runs a small set of **stateful** daemons — `ehash-mint`, `bitcoind`/template provider, JDC, translator, optional LDK node — on one or a few hosts. That profile sits firmly in the systemd/Quadlet/Compose tier; Kubernetes is over-engineering until genuine multi-host scale or multi-tenancy appears.

## Choosing the tier

- **Native systemd units** (no containers) — simplest; pairs with the Nix/NixOS path. Covered in [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md)).
- **Podman Quadlet** — containers that compile to real systemd services. Best when you want image packaging *and* systemd integration on one host.
- **Docker Compose** — single-file orchestration with the most ergonomic health-gated dependency ordering; good for dev parity.
- **Kubernetes** — over-provisioned here: managed clusters cost far more than a VPS, self-hosting is a heavy operational burden, and the gaps Compose/Quadlet leave (rolling updates, auto-rescheduling) are covered on a single host by systemd `Restart=always`. Adopt only at real scale.

## Quadlet: containers as systemd services

Quadlet `.container` files are compiled into real `.service` units (defaulting to `Type=notify`), so the e# stack keeps `systemctl` control and journald logging while expressing dependencies natively. Quadlet **auto-translates** `[Unit]` keys (`After`, `Requires`, `BindsTo`, `PartOf`, …), so `ehash-mint After=bitcoind Requires=bitcoind` works. Health directives in `[Container]` (`HealthCmd`, `HealthInterval`, `HealthRetries`) plus **`Notify=healthy`** postpone the systemd "started" signal until the container passes its health check — giving Compose-like "wait until healthy" semantics for dependents.

Practical notes: Quadlet does **not** support `User=`/`DynamicUser=` (use rootless units under `/etc/containers/systemd/users/`); image pulls can exceed systemd's 90s default, so set `TimeoutStartSec=900`; named volumes (`Volume=ehash-db.volume`) become Podman volumes for the SQLite DB.

## Compose vs Quadlet

The deciding axis is **health-gated dependency ordering**: Compose's `depends_on: condition: service_healthy` is more mature than plain systemd ordering (which only ensures the dependency *process* started). Quadlet narrows this gap with `Notify=healthy` + `After=`/`Requires=`. Pick Compose for single-file convenience and dev parity; pick Quadlet for deep systemd integration, rootless containers, and `podman auto-update`. Either way, the mint must only accept connections after bitcoind is actually responsive — a plain `After=` is not enough for that.

## See Also

- [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md)) — the non-container path; Quadlet builds on the same machinery
- [[building-and-packaging-ehash|Building & Packaging the e# Stack]] ([Building & Packaging the e# Stack](../concepts/building-and-packaging-ehash.md)) — producing the images Quadlet/Compose run
- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md))

## Sources

- [podman-systemd.unit(5) — Quadlet](../../raw/articles/2026-05-27-podman-quadlet-systemd-units.md) — declarative containers as systemd units, health gating
- [Quadlet vs Compose vs Kubernetes](../../raw/articles/2026-05-27-oneuptime-quadlet-vs-compose-vs-k8s.md) — orchestration-tier decision matrix
