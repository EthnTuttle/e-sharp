---
title: "CI/CD Pipeline for a Rust + Nix Project"
category: concept
sources:
  - raw/articles/2026-05-27-rust-github-actions-ci.md
  - raw/articles/2026-05-27-cargo-dist-rust-releases.md
  - raw/articles/2026-05-27-tweag-rust-nix-crane-vs-buildrustpackage.md
created: 2026-05-27
updated: 2026-05-27
tags: [ci-cd, github-actions, rust, nix, cargo-deny, cachix, crane, supply-chain]
aliases: [ehash ci, github actions rust nix, release pipeline]
confidence: medium
volatility: hot
verified: 2026-05-27
summary: "e# has only a docs CI workflow today. A real pipeline adds fmt/clippy/test with caching, Nix builds with a binary cache, cargo-deny supply-chain checks, and a cargo-dist release stage triggered by version tags — checking out the forks/ submodules throughout."
---

# CI/CD Pipeline for a Rust + Nix Project

> e# currently has a single `docs.yml` GitHub Actions workflow — no build, test, lint, supply-chain, or release automation. For a money-handling project this is the largest CI gap. The pieces are well-established; the e# specifics are the `forks/` git submodules and the Nix flake.

## The CI half: test + lint + supply chain

Modern Rust CI on GitHub Actions (avoid the **unmaintained `actions-rs/*` family**):

- Toolchain via `dtolnay/rust-toolchain@stable`; cache with `Swatinem/rust-cache@v2` (caches registry, git, and `target/` — 50–80% faster).
- Check order, cheapest first: `cargo fmt --check` → `cargo clippy --all-targets -D warnings` → `cargo test --all-features --locked` → `cargo doc --no-deps` with `RUSTDOCFLAGS="-D warnings"`.
- **Supply chain**: `cargo-deny` via `EmbarkStudios/cargo-deny-action` (advisories + licenses + banned/duplicate deps) — especially worthwhile on a money project.
- Security hygiene: pin actions to full commit SHAs; avoid `pull_request_target` with untrusted PR code + secrets.
- **Checkout with submodules** — e#'s `forks/` (stratum, sv2-apps, cdk, mujina) are submodules the build needs.

## The Nix half: build with a cache

Because e# is a flake, CI should also build via Nix using `DeterminateSystems/nix-installer-action` plus a binary cache (`cachix/cachix-action` or `magic-nix-cache-action`) so dependency closures aren't rebuilt every run. Migrating the build to **crane** (see [[building-and-packaging-ehash|Building & Packaging the e# Stack]] ([Building & Packaging the e# Stack](../concepts/building-and-packaging-ehash.md))) makes cargo build/clippy/test individually cacheable Nix derivations — aligning the CI build with the production build.

## The CD half: cargo-dist releases

`cargo-dist` (`dist init`) generates a 5-stage `release.yml` (plan → build → host → publish → announce) triggered by a `vX.Y.Z` tag, producing tarballs, checksums, and installers via `cargo-zigbuild`. e# caveats carry over from packaging: the `forks/` submodules make `recursive-tarballs = true` relevant, and the non-Cargo companions (`bitcoind`, `sv2-tp`) need separate handling. Where the deployment target is NixOS, the release artifact can instead be the flake package itself, shipped via [[nixos-deployment|NixOS Deployment]] ([NixOS Deployment](../concepts/nixos-deployment.md)).

## See Also

- [[building-and-packaging-ehash|Building & Packaging the e# Stack]] ([Building & Packaging the e# Stack](../concepts/building-and-packaging-ehash.md)) — what the pipeline produces; crane makes it cacheable
- [[nixos-deployment|NixOS Deployment]] ([NixOS Deployment](../concepts/nixos-deployment.md)) — releasing the flake package as the deploy artifact
- [[observability-and-logging|Observability & Logging]] ([Observability & Logging](../concepts/observability-and-logging.md)) — CI enforces OTel version pins
- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md))

## Sources

- [GitHub Actions for Rust (Rust Project Primer)](../../raw/articles/2026-05-27-rust-github-actions-ci.md) — caching, check order, cargo-deny, actions-rs warning, Nix-in-CI complement
- [cargo-dist book](../../raw/articles/2026-05-27-cargo-dist-rust-releases.md) — the release pipeline generator
- [Building Nix flakes from Rust workspaces (Tweag)](../../raw/articles/2026-05-27-tweag-rust-nix-crane-vs-buildrustpackage.md) — crane for cacheable cargo+Nix CI builds
