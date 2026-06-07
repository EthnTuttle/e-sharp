---
title: "Building Nix flakes from Rust workspaces (Tweag)"
source: "https://www.tweag.io/blog/2022-09-22-rust-nix/"
type: articles
ingested: 2026-05-27
tags: [nix, rust, crane, naersk, buildrustpackage, build-caching, workspace]
summary: "Tweag's canonical comparison of Rust-in-Nix build approaches (buildRustPackage, naersk, crane, cargo2nix). Recommends crane for cacheable workspace builds with separate dependency derivations."
credibility: high
---

# Building Nix flakes from Rust workspaces (Tweag)

Authoritative engineering-blog comparison of Rust-in-Nix build strategies.

## Key findings

- `buildRustPackage` (what e# uses today) does **not** split dependencies from app code — any source change triggers a full rebuild of all dependencies. It's workspace-only (path-dependency separate packages fail).
- **naersk** and **crane** both split third-party deps into a separate derivation, so rebuilds are fast as long as `Cargo.lock` is unchanged.
- **crane** is the recommended modern choice: composes separate Cargo invocations as independent cacheable derivations (deps, clippy, test, coverage, final build), delegating logic to Cargo itself rather than reimplementing it.
- For multi-binary workspaces, crane needs explicit overrides: replace the default `--workspace` via `cargoExtraArgs = "-p <crate>"` plus `cargoBuildCommand`/`cargoCheckCommand` to build a single target.
- **cargo2nix** gives per-crate granularity but forces a generated `Cargo.nix` and has cross-compile bugs.

## Relevance to e#

e# is a multi-binary Cargo workspace currently on `buildRustPackage`, so every change rebuilds all deps. Migrating to **crane** would give cacheable, per-target builds (and integrates cleanly with CI caching via `ipetkov/crane`). The per-crate `cargoExtraArgs = "-p ehash-mint"` pattern applies directly.
