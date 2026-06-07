---
title: "e# Deployment Playbook"
category: topic
sources:
  - raw/articles/2026-05-27-nixpkgs-dockertools-oci-images.md
  - raw/articles/2026-05-27-cargo-dist-rust-releases.md
  - raw/articles/2026-05-27-tweag-rust-nix-crane-vs-buildrustpackage.md
  - raw/articles/2026-05-27-systemd-exec-sandboxing-directives.md
  - raw/articles/2026-05-27-redhat-systemd-hardening-analyze-security.md
  - raw/articles/2026-05-27-systemd-daemon-pitfalls.md
  - raw/articles/2026-05-27-podman-quadlet-systemd-units.md
  - raw/articles/2026-05-27-oneuptime-quadlet-vs-compose-vs-k8s.md
  - raw/articles/2026-05-27-gopaddy-nixos-flake-package-and-module.md
  - raw/repos/2026-05-27-deploy-rs.md
  - raw/articles/2026-05-27-nixos-deploy-tools-comparison.md
  - raw/articles/2026-05-27-determinate-moving-stuff-with-nix-copy.md
  - raw/articles/2026-05-27-sops-nix-secret-management.md
  - raw/articles/2026-05-27-bitcoin-core-systemd-init.md
  - raw/articles/2026-05-27-production-bitcoind-systemd-hardening.md
  - raw/repos/2026-05-27-cdk-mintd-deployment.md
  - raw/articles/2026-05-27-optech-static-channel-backups.md
  - raw/articles/2026-05-27-ldk-channelmanager-persistence.md
  - raw/articles/2026-05-27-rust-tracing-opentelemetry-observability.md
  - raw/articles/2026-05-27-opentelemetry-rust-official.md
  - raw/articles/2026-05-27-rust-github-actions-ci.md
  - raw/articles/2026-05-27-nginx-vs-caddy-reverse-proxy-tls.md
created: 2026-05-27
updated: 2026-05-27
tags: [deployment, devops, ehash, linux, nix, systemd, playbook]
aliases: [deploying ehash, ehash devops, e# deployment]
confidence: high
volatility: warm
verified: 2026-05-27
summary: "End-to-end synthesis: how to take the dev-only e# stack (Nix flake + justfile + mprocs) to production on Linux. Recommends a Nix-native path (flake package → NixOS module → deploy-rs) with sops-nix secrets, a backup posture driven by three loss domains, and the CI/CD currently missing."
---

# e# Deployment Playbook

> e# today is **dev-only**: a Nix flake for the shell, a `justfile`, and `mprocs` to run the stack locally. There is no release CI, no production service definitions, no secrets/backup story. This playbook ties together the [concept articles](../concepts/_index.md) into a recommended path from that starting point to a hardened Linux deployment of a custodial mining-share mint.

## What gets deployed

A working e# deployment is a **multi-service, stateful, money-handling** system, not a single binary:

- `ehash-mint` — Sv2 Noise listener (:34266), Cashu HTTP API (:8092), SQLite keyset-lifecycle DB, optional bitcoind RPC, optional LDK Lightning node (:9735). Configured by TOML + `EHASH_MINT__` env overrides.
- `ehash-jdc`, `ehash-translator` — from the sv2-apps fork.
- A template provider (`sv2-tp`) / `bitcoind`.
- Critical non-rederivable state: the SQLite DB, the LDK `storage_dir`, and the secrets (Noise authority key, mint seed, RPC creds).

This shape drives every decision below.

## Recommended path (Nix-native)

Because e# is already a flake, the lowest-friction, most reproducible path is Nix end-to-end:

1. **Build** — migrate from `buildRustPackage` to **crane** for cacheable per-binary builds. See [[building-and-packaging-ehash|Building & Packaging the e# Stack]] ([Building & Packaging the e# Stack](../concepts/building-and-packaging-ehash.md)).
2. **Package as a service** — expose `nixosModules.ehash-mint` (typed options + a hardened systemd unit + dedicated user + `StateDirectory`) from the same flake. See [[nixos-deployment|NixOS Deployment]] ([NixOS Deployment](../concepts/nixos-deployment.md)).
3. **Harden** — apply the systemd sandboxing directive set as a drop-in and measure with `systemd-analyze security`; handle SIGTERM, crash-loops, and resource limits. See [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md)).
4. **Secrets** — keep the Noise key, mint seed, and RPC password out of the world-readable Nix store with **sops-nix**, delivered via `LoadCredential=`/`EnvironmentFile=`. See [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md)).
5. **Deploy** — push with **deploy-rs** (magic rollback) for a single host, or colmena if you split mint and node onto separate hosts. See [[nixos-deployment|NixOS Deployment]] ([NixOS Deployment](../concepts/nixos-deployment.md)).
6. **Expose** — Caddy in front of the Cashu API (:8092) for automatic TLS; firewall the Noise Sv2 port and RPC. See [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md)).
7. **Observe** — extend the existing JSON `tracing` logs with Prometheus metrics and (later) OTLP traces. See [[observability-and-logging|Observability & Logging]] ([Observability & Logging](../concepts/observability-and-logging.md)).
8. **Back up** — protect the three loss domains, with continuous atomic LDK persistence as the sharpest edge. See [[stateful-data-backups-and-custody|Stateful Data, Backups & Key Custody]] ([Stateful Data, Backups & Key Custody](../concepts/stateful-data-backups-and-custody.md)).
9. **Automate** — add the missing build/test/lint/supply-chain CI and a tag-driven release. See [[cicd-pipeline|CI/CD Pipeline]] ([CI/CD Pipeline](../concepts/cicd-pipeline.md)).

## Alternative paths

- **Containers (Podman Quadlet)** — if you prefer images over a NixOS host: build Nix OCI images (`streamLayeredImage`) and run them as Quadlet `.container` units, which keep systemd-native ordering and `Notify=healthy` gating so the mint waits for a *responsive* bitcoind. See [[container-orchestration-options|Container Orchestration Options]] ([Container Orchestration Options](../concepts/container-orchestration-options.md)).
- **Non-NixOS host** — `nix copy` the flake closure to a stock Debian/Ubuntu box, `nix profile install`, and hand-write the systemd unit. See [[nixos-deployment|NixOS Deployment]] ([NixOS Deployment](../concepts/nixos-deployment.md)).
- **cargo-dist tarballs** — fastest to stand up, but only covers the Rust binaries (not `bitcoind`/`sv2-tp`) and lacks the closure-level reproducibility. Best as the *release* mechanism feeding a systemd deploy. See [[building-and-packaging-ehash|Building & Packaging the e# Stack]] ([Building & Packaging the e# Stack](../concepts/building-and-packaging-ehash.md)).
- **Kubernetes** — over-provisioned for a handful of stateful services on one/few hosts; defer until real scale.

## Cross-cutting principles

- **Treat it as money infrastructure.** Hardening, secrets, and backups are first-class, not afterthoughts. The mint's `StateDirectory` must survive aggressive sandboxing; secrets must never enter `/nix/store`; LDK channel state must be persisted atomically, never snapshotted live.
- **Heterogeneous network surface.** The HTTP API gets a TLS proxy; the Noise Sv2 port and RPC do not — they get firewalls and the Noise key as their auth boundary.
- **One flake, many outputs.** The same flake should yield the dev shell, the binaries, the OCI images, and the NixOS module — a single source of truth for build *and* deploy.
- **Three loss domains, three strategies.** bitcoind (rederivable), SQLite keyset DB (back up before upgrade; consider postgres), LDK channel state (continuous redundant persistence).

## See Also

- [[building-and-packaging-ehash|Building & Packaging the e# Stack]] ([Building & Packaging the e# Stack](../concepts/building-and-packaging-ehash.md))
- [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md))
- [[container-orchestration-options|Container Orchestration Options]] ([Container Orchestration Options](../concepts/container-orchestration-options.md))
- [[nixos-deployment|NixOS Deployment]] ([NixOS Deployment](../concepts/nixos-deployment.md))
- [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md))
- [[bitcoin-lightning-mint-operations|Bitcoin/Lightning/Mint Operations]] ([Bitcoin/Lightning/Mint Operations](../concepts/bitcoin-lightning-mint-operations.md))
- [[stateful-data-backups-and-custody|Stateful Data, Backups & Key Custody]] ([Stateful Data, Backups & Key Custody](../concepts/stateful-data-backups-and-custody.md))
- [[observability-and-logging|Observability & Logging]] ([Observability & Logging](../concepts/observability-and-logging.md))
- [[cicd-pipeline|CI/CD Pipeline]] ([CI/CD Pipeline](../concepts/cicd-pipeline.md))
- [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md))
- [[deployment-tooling-reference|Deployment Tooling Reference]] ([Deployment Tooling Reference](../references/deployment-tooling-reference.md))

## Sources

This topic synthesizes all 22 sources ingested in the 2026-05-27 research round; see the per-concept articles above for the specific source backing each section, and [raw/_index.md](../../raw/_index.md) for the full list.
