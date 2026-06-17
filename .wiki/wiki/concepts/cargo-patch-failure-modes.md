---
title: "Cargo [patch] Failure Modes"
category: concept
sources:
  - raw/articles/2026-06-17-cargo-patch-failure-modes-diagnostics.md
created: 2026-06-17
updated: 2026-06-17
tags: [cargo, rust, patch, diagnostics, failure-modes, testing]
aliases: [cargo patch debugging, dependency conflicts, diamond deps]
confidence: high
volatility: cold
verified: 2026-06-17
summary: "Six failure modes when maintaining Rust forks via [patch] sections: silent bypass, diamond type confusion, trait coherence, API drift, feature unification, and FFI ODR violations. Each with diagnostic commands and prevention strategies."
---

# Cargo [patch] Failure Modes

> When multiple forked dependencies interact through `[patch.crates-io]` in a Cargo workspace, six distinct failure modes emerge. Most are silent (code compiles) until runtime or produce confusing error messages. Understanding these prevents hours of debugging after fork rebases.

## Background

- `[patch]` applies transitively through the entire dependency tree
- Only recognized in the root workspace manifest (member patches silently ignored)
- Version numbers in patches are significant — Cargo uses greedy resolution

## The Six Failure Modes

### 1. Silent Patch Bypass

Fork's version number doesn't satisfy what dependents require → patch silently ignored, upstream version used.

**Detection**: `cargo tree -i <forked-crate> --workspace` shows unexpected version source.

**Fix**: Ensure fork's `version` in Cargo.toml matches dependents' semver ranges.

### 2. Diamond Dependency Type Confusion

Patch replaces the crate in some paths but not others → "expected `Foo`, found `Foo`" with identical type names.

**Detection**: `cargo tree -d --workspace` shows duplicate versions.

**Fix**: Ensure ALL dependency paths resolve to the patched version. May need to patch additional sources beyond `crates-io`.

### 3. Trait Coherence Failure

Two versions of a crate are publicly reachable → trait implementations create ambiguity.

**Detection**: Build failure with confusing coherence errors; `cargo tree -d` confirms duplicates.

**Fix**: Patch must cover ALL registry sources. Check with `exported-private-dependencies` lint.

### 4. API Drift / Semantic Conflicts (Runtime)

Upstream evolves; rebase compiles but behavioral assumptions violated.

**Detection**: `cargo-semver-checks` pre-rebase; integration tests post-rebase.

**Key stat**: 17.2% of crates violate semver at least once (1 in 31 releases). Cannot rely on changelog accuracy.

### 5. Feature Unification Surprises

Workspace feature unification enables unexpected features, changing code paths.

**Detection**: `cargo tree -e features -i <forked-crate> --workspace`

**Fix**: Explicitly specify features; test with feature inspection.

### 6. -sys Crate / FFI One-Definition-Rule

Native library wrapper at two versions → linker errors or undefined behavior.

**Detection**: `cargo tree -d` for -sys crates; `links` field should prevent.

**Fix**: Always patch -sys crates workspace-wide.

## Diagnostic Command Reference

| Problem | Command |
|---------|---------|
| Find all duplicates | `cargo tree -d --workspace` |
| Why is a crate included? | `cargo tree -i crate_name --workspace` |
| What features are active? | `cargo tree -e features -i crate_name --workspace` |
| Full tree (no dedup) | `cargo tree --no-dedupe` |
| Resolver debug logging | `env CARGO_LOG=cargo::core::resolver=trace cargo update` |

## Post-Rebase Verification Pipeline

```bash
cargo-semver-checks check-release --baseline-rev <old> --current-rev <new>  # pre-rebase
cargo tree -d --workspace                                                    # no duplicates
cargo tree -i <forked-crate> --workspace                                    # patch active
cargo tree -e features -i <forked-crate> --workspace                        # features correct
cargo build --workspace --all-features                                       # compiles
cargo test --workspace                                                       # passes
cargo +nightly udeps --workspace                                            # no dead deps
cargo deny check advisories bans                                            # CI gate
```

## See Also

- [[fork-submodule-maintenance-patterns|Fork Maintenance Patterns]] — avoiding these failures by design
- [[llm-assisted-fork-rebase|LLM-Assisted Fork Rebase]] — when failures require semantic understanding to fix
- [[building-and-packaging-ehash|Building & Packaging]] — the workspace build that exercises these patches

## Sources

- [Cargo Patch Failure Modes and Diagnostics](../../raw/articles/2026-06-17-cargo-patch-failure-modes-diagnostics.md)
