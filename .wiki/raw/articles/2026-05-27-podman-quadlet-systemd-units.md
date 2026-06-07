---
title: "podman-systemd.unit(5) — Quadlet (official Podman docs)"
source: "https://docs.podman.io/en/latest/markdown/podman-systemd.unit.5.html"
type: articles
ingested: 2026-05-27
tags: [podman, quadlet, systemd, containers, orchestration, health-checks]
summary: "Official Podman spec for Quadlet .container files — declarative containers compiled into real systemd .service units, with native dependency ordering and health-gated startup."
credibility: high
---

# podman-systemd.unit(5) — Quadlet

Official Podman documentation. The "containers but still systemd" middle path.

## Key findings

- `.container` files are compiled by a generator into real `.service` units, defaulting to `Type=notify` so systemd tracks container readiness. Sections: `[Unit]`, `[Container]` (maps to `podman run`), `[Service]`, `[Install]`.
- Quadlet **auto-translates** `[Unit]` dependency keys (`Wants`, `Requires`, `Requisite`, `BindsTo`, `PartOf`, `Before`, `After`) to the generated service — so `mint After=bitcoind Requires=bitcoind` works natively. Network ordering is implicit.
- Health directives in `[Container]`: `HealthCmd`, `HealthInterval`, `HealthRetries`, `HealthTimeout`, `HealthStartPeriod`, `HealthOnFailure=kill` (lets systemd restart unhealthy containers). `Notify=healthy` **postpones the systemd "started" signal until the container passes its health check** — the bridge that gives Compose-like "wait until healthy" semantics for dependents.
- Rootless: Quadlet does **not** support `User=`/`DynamicUser=`; place units in `/etc/containers/systemd/users/` or `~/.config/containers/systemd/`. Named volumes via `Volume=foo.volume` become `systemd-foo` Podman volumes.
- Image pulls can exceed systemd's 90s default start timeout — set `TimeoutStartSec=900`. Supports drop-ins (`foo.container.d/*.conf`) and `podman auto-update`.

## Relevance to e#

If e# containerizes, Quadlet runs the stack as native systemd services with `systemctl` control and journald logging, while expressing `ehash-mint After=/Requires=bitcoind`. Use `Notify=healthy` + health checks so the mint only starts after bitcoind is actually responsive.
