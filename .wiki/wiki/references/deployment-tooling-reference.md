---
title: "Deployment Tooling Reference"
category: reference
sources:
  - raw/articles/2026-05-27-nixpkgs-dockertools-oci-images.md
  - raw/articles/2026-05-27-cargo-dist-rust-releases.md
  - raw/articles/2026-05-27-tweag-rust-nix-crane-vs-buildrustpackage.md
  - raw/repos/2026-05-27-deploy-rs.md
  - raw/articles/2026-05-27-sops-nix-secret-management.md
  - raw/articles/2026-05-27-podman-quadlet-systemd-units.md
  - raw/repos/2026-05-27-cdk-mintd-deployment.md
  - raw/articles/2026-05-27-rust-github-actions-ci.md
  - raw/articles/2026-05-27-nginx-vs-caddy-reverse-proxy-tls.md
created: 2026-05-27
updated: 2026-05-27
tags: [reference, tooling, devops, links]
aliases: [ehash tool list, devops tools reference]
confidence: high
volatility: hot
verified: 2026-05-27
summary: "Curated, link-rich tool index for deploying the e# stack to Linux, grouped by facet, with a one-line role for each and the e#-relevant note. Includes high-value tools surfaced but not yet ingested as a source."
---

# Deployment Tooling Reference

> Quick index of the concrete tools referenced across the [deployment playbook](../topics/ehash-deployment-playbook.md), grouped by facet. Each row: tool — role — e# note.

## Build & packaging

| Tool | Role | e# note |
|---|---|---|
| [crane](https://crane.dev/) | Cacheable Nix builds for Cargo workspaces | Migrate from `buildRustPackage`; use `-p ehash-mint` per-target |
| [cargo-dist](https://axodotdev.github.io/cargo-dist/book/) | Rust release tarballs + installers + CI | `recursive-tarballs` for `forks/` submodules; doesn't cover `bitcoind` |
| `pkgs.dockerTools` ([nixpkgs](https://github.com/NixOS/nixpkgs/blob/master/doc/build-helpers/images/dockertools.section.md)) | Reproducible OCI images from Nix | `streamLayeredImage`; add `cacert`, DB volume |
| [cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild) | Cross-compilation backend | Used by cargo-dist for Linux targets |

## Service management & orchestration

| Tool | Role | e# note |
|---|---|---|
| systemd ([exec(5)](https://man7.org/linux/man-pages/man5/systemd.exec.5.html)) | Default daemon supervisor + sandbox | `StateDirectory` + `DynamicUser` + `ProtectSystem=strict` |
| `systemd-analyze security` | Measures unit exposure | Iterate hardening to SECURE |
| [Podman Quadlet](https://docs.podman.io/en/latest/markdown/podman-systemd.unit.5.html) | Containers as systemd services | `Notify=healthy` gates mint on bitcoind |
| Docker Compose | Single-file orchestration | Best `depends_on: condition: service_healthy` |

## Nix deployment & IaC

| Tool | Role | e# note |
|---|---|---|
| [deploy-rs](https://github.com/serokell/deploy-rs) | Flake-native remote deploy | Magic rollback; no secrets (pair w/ sops-nix) |
| [colmena](https://github.com/zhaofengli/colmena) | Multi-host NixOS deploy | Cross-host references; built-in secrets |
| `nixos-rebuild --target-host` | Built-in single-host deploy | Simplest; no auto-rollback |
| `nix copy` ([Determinate](https://determinate.systems/blog/moving-stuff-around-with-nix/)) | Ship closures to non-NixOS hosts | Then `nix profile install` + hand-written unit |

## Secrets

| Tool | Role | e# note |
|---|---|---|
| [sops-nix](https://github.com/Mic92/sops-nix) | Encrypted secrets → tmpfs at activation | Recommended; `restartUnits`, `owner` |
| [agenix](https://github.com/ryantm/agenix) | Simpler age-only secrets | Needs `--rekey` on key changes |

## Bitcoin / Lightning / mint

| Tool | Role | e# note |
|---|---|---|
| [Bitcoin Core init docs](https://github.com/bitcoin/bitcoin/blob/master/doc/init.md) | bitcoind systemd unit + RPC auth | Cookie auth for co-located mint |
| [CDK cdk-mintd](https://github.com/cashubtc/cdk/tree/main/crates/cdk-mintd) | The mint stack e# embeds | postgres for prod; back up before upgrade |
| [LDK](https://lightningdevkit.org/building-a-node-with-ldk/setting-up-a-channel-manager/) | Lightning node for melt | Atomic blocking ChannelMonitor persistence |
| [Bitcoin Optech: SCBs](https://bitcoinops.org/en/topics/static-channel-backups/) | Static channel backups | Last resort only; no live balance |

## Observability, CI/CD, network

| Tool | Role | e# note |
|---|---|---|
| [tracing](https://docs.rs/tracing) + [OpenTelemetry Rust](https://opentelemetry.io/docs/languages/rust/) | Logs/metrics/traces | Pin OTel versions; JSON logs already present |
| Prometheus + Grafana + Alertmanager | Metrics + dashboards + alerts | Scrape via `opentelemetry-prometheus` |
| [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) | Supply-chain checks | Advisories + licenses on a money project |
| `Swatinem/rust-cache`, `DeterminateSystems/nix-installer-action`, cachix | CI caching | Avoid unmaintained `actions-rs/*` |
| [Caddy](https://caddyserver.com/) / nginx | TLS-terminating reverse proxy | Caddy for auto-TLS on the :8092 API |

## High-value tools surfaced but not yet ingested

These appeared in research as strong candidates for a future round (not yet backed by a raw source here): **nix2container** (faster Nix→registry repush than dockerTools), **cargo-chef** (Docker dependency-layer caching, ~29 MB distroless sweet spot), **magic-nix-cache** / **cachix-action** (Nix CI cache, the Nix-in-CI half), and **VACUUM INTO / sqlite3 .backup** mechanics for live WAL-mode SQLite snapshots.

## See Also

- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md)) — the narrative that uses these tools

## Sources

- Aggregated from the 2026-05-27 research round; see [raw/_index.md](../../raw/_index.md) for the full source list backing each tool.
