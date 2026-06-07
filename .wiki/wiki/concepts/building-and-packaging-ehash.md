---
title: "Building & Packaging the e# Stack for Linux"
category: concept
sources:
  - raw/articles/2026-05-27-nixpkgs-dockertools-oci-images.md
  - raw/articles/2026-05-27-cargo-dist-rust-releases.md
  - raw/articles/2026-05-27-tweag-rust-nix-crane-vs-buildrustpackage.md
created: 2026-05-27
updated: 2026-05-27
tags: [nix, rust, packaging, oci-images, cargo-dist, crane, build]
aliases: [ehash packaging, building ehash, ehash artifacts]
confidence: high
volatility: warm
verified: 2026-05-27
summary: "Three artifact strategies for shipping the e# Rust+Nix workspace to Linux: a Nix-built OCI image, a hand-written multi-stage Dockerfile, or a cargo-dist tarball. Each maps differently onto e#'s multi-binary, Nix-flake build."
---

# Building & Packaging the e# Stack for Linux

> e# is a multi-binary Cargo workspace built today with a Nix flake (`rustPlatform.buildRustPackage`). Turning that into a deployable artifact has three viable paths — a Nix-built OCI image, a hand-written Dockerfile, or a `cargo-dist` tarball — each with different reproducibility, size, and effort trade-offs, complicated by the fact that the deployment bundle is *not* a single binary.

## The build itself: buildRustPackage vs crane

e# currently uses `buildRustPackage`, which does **not** separate third-party dependencies from app code — any source change rebuilds every dependency. For a multi-binary workspace this is slow. The well-established alternative is **crane**, which composes separate, cacheable Cargo derivations (deps, clippy, test, final build) and delegates logic to Cargo itself. For e#'s multiple binaries, crane needs per-target overrides: `cargoExtraArgs = "-p ehash-mint"` plus `cargoBuildCommand`/`cargoCheckCommand`. Migrating to crane also unlocks cacheable Nix builds in CI (see [[cicd-pipeline|CI/CD Pipeline]] ([CI/CD Pipeline](../concepts/cicd-pipeline.md))).

## Three artifact strategies

| Strategy | Reproducible | Size | Fit for e# |
|---|---|---|---|
| **Nix-built OCI** (`dockerTools.streamLayeredImage`) | Yes, by construction | Minimal (closure only) | Best — reuses the flake; one source of truth; per-store-path layers cache well |
| **Multi-stage Dockerfile** (cargo-chef + distroless) | Manual | ~29 MB sweet spot | Familiar to any Docker team, but duplicates the deps already in the flake |
| **cargo-dist tarball + systemd** | Partial | Single binary | Lowest effort; auto-generates release CI; no container runtime on the server |

**Nix-built OCI** is the most consistent with e#'s existing flake. `streamLayeredImage` emits a script that streams the image without materializing a tarball in the store, and is reproducible by default (static `1970-01-01` timestamp). Because Nix images contain only the closure (no base OS), you must explicitly add `pkgs.cacert` (the mint serves/consumes TLS) and declare a writable volume for the SQLite DB.

**cargo-dist** is the fastest route from e#'s current "just a justfile" state to real CD: it produces tarballs + installers and generates a 5-stage GitHub Actions `release.yml` triggered by a `vX.Y.Z` tag, using `cargo-zigbuild` for cross-compilation. Two caveats for e#: (1) the bundle includes non-Cargo companions (`bitcoind`, `sv2-tp`) that fall outside cargo-dist's model, and (2) the `forks/` git submodules make its `recursive-tarballs = true` option directly relevant.

## The multi-binary problem

The single biggest packaging wrinkle: a working deployment is not one binary. It is `ehash-mint` **plus** `ehash-jdc`, `ehash-translator`, a template provider (`sv2-tp`), and `bitcoind`. The Nix-image/closure path handles this most naturally because the flake can reference all of them (including non-Rust binaries) as closure inputs. A `cargo-dist` tarball or a single-binary Dockerfile only covers the Rust crates — the companions need separate handling. This pushes most real e# deployments toward either the [[nixos-deployment|NixOS module]] ([NixOS module](../concepts/nixos-deployment.md)) path or per-service container images orchestrated together (see [[container-orchestration-options|Container Orchestration Options]] ([Container Orchestration Options](../concepts/container-orchestration-options.md))).

## See Also

- [[nixos-deployment|NixOS Deployment]] ([NixOS Deployment](../concepts/nixos-deployment.md)) — the Nix-native path that ships the same flake package as a service
- [[cicd-pipeline|CI/CD Pipeline]] ([CI/CD Pipeline](../concepts/cicd-pipeline.md)) — where these artifacts get built and released
- [[container-orchestration-options|Container Orchestration Options]] ([Container Orchestration Options](../concepts/container-orchestration-options.md)) — running the resulting images
- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md)) — end-to-end synthesis

## Sources

- [pkgs.dockerTools — nixpkgs manual](../../raw/articles/2026-05-27-nixpkgs-dockertools-oci-images.md) — Nix-native OCI image builders and reproducibility
- [cargo-dist book](../../raw/articles/2026-05-27-cargo-dist-rust-releases.md) — tarball/installer generation + release CI
- [Building Nix flakes from Rust workspaces (Tweag)](../../raw/articles/2026-05-27-tweag-rust-nix-crane-vs-buildrustpackage.md) — buildRustPackage vs crane for cacheable builds
