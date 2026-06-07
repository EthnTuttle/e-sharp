---
title: "NixOS Deployment & IaC for e#"
category: concept
sources:
  - raw/articles/2026-05-27-gopaddy-nixos-flake-package-and-module.md
  - raw/repos/2026-05-27-deploy-rs.md
  - raw/articles/2026-05-27-nixos-deploy-tools-comparison.md
  - raw/articles/2026-05-27-determinate-moving-stuff-with-nix-copy.md
created: 2026-05-27
updated: 2026-05-27
tags: [nix, nixos, nixos-module, deploy-rs, colmena, nix-copy, iac, deployment]
aliases: [nixos module ehash, deploy-rs, ehash iac]
confidence: high
volatility: warm
verified: 2026-05-27
summary: "Since e# already uses a Nix flake, the natural production path is a NixOS module (package + typed options + hardened systemd unit) deployed with deploy-rs/colmena/nixos-rebuild — or, for non-NixOS hosts, a `nix copy` closure."
---

# NixOS Deployment & IaC for e#

> e# is already a Nix flake with `buildRustPackage`, so the lowest-friction production path is Nix-native: expose a NixOS module from the same flake, then push it to one or a few hosts with a rollback-safe deploy tool. Non-NixOS hosts can still consume the flake via `nix copy`.

## Step 1: package + module in one flake

The canonical pattern exposes three things from the flake:

1. **`packages.${system}.ehash-mint`** — the existing `buildRustPackage` derivation.
2. **`nixosModules.ehash-mint`** — a module defining `options.services.ehash-mint` (typed: ports, config path, network, data dir) and a `config = mkIf cfg.enable { ... }` block that wires up `systemd.services.ehash-mint` (with the hardening from [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md))), a dedicated system user, and `StateDirectory`.
3. **`overlays.default`** — so the package is available to the system config.

A host then just adds `nixosModules.ehash-mint` to its `modules` and sets `services.ehash-mint.enable = true;`. Typed options mean misconfiguration is caught at evaluation time rather than at runtime.

## Step 2: pick a remote deploy tool

| Tool | Multi-host | Auto-rollback | Notes |
|---|---|---|---|
| `nixos-rebuild --target-host` | one per invocation | no | Built-in, stable, simplest for a single host |
| **deploy-rs** | yes | **yes (magic rollback)** | Flake-native; reverts if SSH isn't confirmed post-activation — prevents lockouts |
| colmena | yes (native) | yes | Cross-host references (proxy/Prometheus/wireguard mesh); built-in secrets |
| NixOps | — | — | Effectively abandonware — avoid for new projects |

For a single e# host, `nixos-rebuild --target-host` suffices. For rollback safety, **deploy-rs**: it consumes the flake's `nixosConfigurations` directly and auto-reverts to the previous generation if the deploy can't be confirmed within `confirmTimeout` — valuable for a money service where a bad push shouldn't strand the host. If e# grows to multiple coordinated hosts (separate mint and bitcoind/LN boxes scraped by a Prometheus host), colmena's cross-host references win. deploy-rs has **no built-in secrets** — pair it with sops-nix (see [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md))).

## Step 3 (alternative): non-NixOS hosts via nix copy

If a target must stay stock Debian/Ubuntu, you don't need full NixOS. Build the flake package in CI, then `nix copy --to ssh-ng://user@host ".#packages.x86_64-linux.ehash-mint"` — Nix computes and ships the full content-addressed, signature-verified closure. On the host, `nix profile install` it (versioned, rollback-able) and write a hand-authored hardened systemd unit. This keeps the reproducible Nix build without committing the host to NixOS.

## Nix vs Ansible/Terraform

NixOS wins on *configuration management* (atomic changes with rollback; Ansible can fail halfway into an undefined state). The common hybrid is **Terraform/CDKTF provisions the host/DNS/firewall, then NixOS (deploy-rs/colmena) owns the software layer**. Ansible remains a fine alternative when the host can't be NixOS — a role drops the binary and templates a systemd unit — at the cost of reproducibility and atomic rollback.

## See Also

- [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md)) — the unit the module generates
- [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md)) — sops-nix fills deploy-rs's secrets gap
- [[building-and-packaging-ehash|Building & Packaging the e# Stack]] ([Building & Packaging the e# Stack](../concepts/building-and-packaging-ehash.md)) — the flake package the module ships
- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md))

## Sources

- [Adding a package and service to NixOS using flakes (gopaddy.ch)](../../raw/articles/2026-05-27-gopaddy-nixos-flake-package-and-module.md) — the package + module pattern
- [deploy-rs (serokell)](../../raw/repos/2026-05-27-deploy-rs.md) — flake-native deploy with magic rollback
- [NixOS deploy tools comparison (Discourse)](../../raw/articles/2026-05-27-nixos-deploy-tools-comparison.md) — deploy-rs vs colmena vs nixos-rebuild vs NixOps
- [Moving stuff around with Nix (Determinate)](../../raw/articles/2026-05-27-determinate-moving-stuff-with-nix-copy.md) — `nix copy` to non-NixOS hosts
