---
title: "Cargo [patch] Failure Modes and Diagnostic Strategies"
source: https://doc.rust-lang.org/cargo/reference/resolver.html
type: article
tags: [cargo, rust, patch, diamond-dependency, trait-coherence, diagnostics]
created: 2026-06-17
summary: "Six distinct failure modes when maintaining Rust forks via [patch] sections, with diagnostic commands and testing strategies for each."
confidence: high
---

# Cargo [patch] Failure Modes and Diagnostic Strategies

## Background

Cargo's `[patch]` section applies transitively through the entire dependency tree. A single patch in the workspace root redirects all transitive users of a crate. Patches are ONLY recognized in the root manifest — patches in member crate Cargo.toml files are silently ignored.

## Failure Mode 1: Silent Patch Bypass

**Cause**: Fork's Cargo.toml declares a version number that doesn't satisfy what workspace members' dependencies require.

**Symptom**: The [patch] is silently ignored; the upstream version is used instead. Everything compiles but you're not running your fork's code.

**Detection**:
```bash
cargo tree -i <forked-crate> --workspace
```
Shows unexpected version source if patch isn't being used.

**Prevention**: Ensure fork's `version` field in Cargo.toml matches what dependents' semver ranges allow. Cargo uses greedy resolution selecting the maximum matching version.

## Failure Mode 2: Diamond Dependency Type Confusion

**Cause**: Patch replaces the crate in some dependency paths but not others (e.g., a transitive dependency also depends on the original through a different registry source).

**Symptom**: "expected `Foo`, found `Foo`" — identical type names in error messages but compiler treats them as different types.

**Detection**:
```bash
cargo tree -d --workspace
```
Shows duplicate versions of the patched crate.

**Prevention**: Verify with `cargo tree -d` after applying patches; ensure ALL paths through the graph resolve to the patched version.

**Root cause**: SemVer-compatible versions are unified, but incompatible versions build separately. Types from different versions are distinct to the compiler even though they have identical names.

## Failure Mode 3: Trait Coherence Failure

**Cause**: Forked crate's types are used in trait implementations, but another dependency path pulls the original version; trait impls become ambiguous across the two type universes.

**Symptom**: Conflicting trait implementations, "the trait bound is not satisfied" with types that look correct.

**Detection**: Build failure with confusing coherence errors; `cargo tree -d` confirms duplicate.

**Prevention**: Ensure [patch] covers ALL registry sources the crate is pulled from. RFC 3516 (public/private dependencies) partially addresses this with the `exported-private-dependencies` lint.

**Technical detail**: When two versions of a crate are publicly reachable, trait implementations create ambiguity. Making a dependency `public = true` can itself be a breaking change if the caller depends on the same crate with a different semver-incompatible version.

## Failure Mode 4: API Drift / Semantic Conflicts

**Cause**: Upstream evolves faster than fork patches; rebase compiles but behavioral assumptions are violated.

**Symptom**: Runtime failures, incorrect behavior, data corruption (compiles fine!).

**Detection**:
```bash
# Pre-rebase: detect API changes
cargo-semver-checks check-release --baseline-rev <old-tag> --current-rev <new-tag>
```

**Prevention**: Write "dependency behavior tests" that assert expected behavior of the fork's API surface; run before and after rebase.

**Key finding (cargo-semver-checks research)**: 17.2% of crates violated semver at least once — roughly 1 in 31 releases contains a violation. Fork maintainers rebasing onto new upstream releases face cumulative risk. Most maintainers confirmed findings were previously unknown.

## Failure Mode 5: Feature Unification Surprises

**Cause**: Workspace feature unification (resolver v1) enables unexpected features in the forked crate, changing behavior or activating/deactivating code paths.

**Symptom**: Forked code path is activated/deactivated unexpectedly; behavior changes without obvious code change.

**Detection**:
```bash
cargo tree -e features -i <forked-crate> --workspace
```

**Prevention**: Explicitly specify features in [patch] dependency; test with feature inspection.

## Failure Mode 6: -sys Crate / FFI One-Definition-Rule

**Cause**: Native library wrapper (-sys crate) exists at two versions due to incomplete patching. C doesn't support two versions of the same library.

**Symptom**: Linker errors (best case) or undefined behavior at runtime (worst case).

**Detection**: `cargo tree -d` for -sys crates; Cargo's `links` field should prevent this but only if correctly declared.

**Prevention**: Always patch -sys crates workspace-wide; verify `links` field prevents duplication.

## Diagnostic Command Reference

```bash
# Find all duplicate dependencies
cargo tree -d --workspace

# Understand why a crate is included
cargo tree -i crate_name --workspace

# Show why a crate has specific features
cargo tree -e features -i crate_name --workspace

# See only direct dependencies
cargo tree --depth 1

# Full tree with no deduplication
cargo tree --no-dedupe

# Enable detailed resolver logging
env CARGO_LOG=cargo::core::resolver=trace cargo update

# Package format with features
cargo tree --format "{p} {f}"

# Library names for use statements
cargo tree --format "{lib}"
```

## Recommended Testing Pipeline for Fork Rebases

```bash
# 1. Pre-rebase: Detect upstream API changes
cargo-semver-checks check-release --baseline-rev <old-tag> --current-rev <new-tag>

# 2. Post-rebase: Verify no duplicate crates
cargo tree -d --workspace

# 3. Post-rebase: Verify patch is actually being used
cargo tree -i <forked-crate> --workspace

# 4. Post-rebase: Check feature activation
cargo tree -e features -i <forked-crate> --workspace

# 5. Post-rebase: Full workspace build
cargo build --workspace --all-features

# 6. Post-rebase: Full test suite
cargo test --workspace

# 7. Post-rebase: Check for unused deps
cargo +nightly udeps --workspace

# 8. CI gate: Deny duplicate versions
cargo deny check advisories bans
```

## Additional Tools

- **cargo-deny**: Detects security vulnerabilities, license issues, unacceptable dependencies, AND version duplicates
- **cargo-udeps**: Identifies unused dependencies that may remain after fork rebases change internal structure
- **cargo-semver-checks**: 26 distinct lint checks detecting semver violations with automated witness generation
