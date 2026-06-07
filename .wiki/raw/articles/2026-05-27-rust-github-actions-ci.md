---
title: "GitHub Actions for Rust — modern CI setup (Rust Project Primer)"
source: "https://rustprojectprimer.com/ci/github.html"
type: articles
ingested: 2026-05-27
tags: [rust, ci-cd, github-actions, cargo-deny, caching, supply-chain]
summary: "Modern blueprint for Rust CI on GitHub Actions: toolchain, caching, check ordering, supply-chain scanning, and the deprecated actions-rs trap to avoid."
credibility: medium
---

# GitHub Actions for Rust — modern CI setup

Turnkey blueprint for the build/test/clippy/fmt + supply-chain CI that e# currently lacks (it has only a docs workflow).

## Key findings

- Modern action set: `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2` (caches `~/.cargo/registry`, `~/.cargo/git`, `target/`; 50–80% faster), `taiki-e/install-action` (prebuilt cargo subcommands like nextest/audit), optionally `mozilla-actions/sccache-action`.
- Recommended check order (cheapest first): `cargo fmt --check` → `cargo clippy --all-targets -D warnings` → `cargo test --all-features --locked` → `cargo doc --no-deps` with `RUSTDOCFLAGS="-D warnings"`.
- Supply chain: `cargo audit` or, preferred, **`cargo-deny`** via `EmbarkStudios/cargo-deny-action` (advisories + licenses + duplicate/banned deps).
- **The entire `actions-rs/*` family is unmaintained — do not use it**; migrate to the actions above.
- Security hygiene: pin actions to full commit SHAs (not mutable tags); avoid `pull_request_target` when checking out untrusted PR code with secret access.
- Nix-in-CI complement (well-documented elsewhere): `DeterminateSystems/nix-installer-action`, `magic-nix-cache-action`, `cachix/cachix-action`, and `ipetkov/crane` for cacheable cargo+Nix builds.

## Relevance to e#

e# has forks/ submodules and a Nix flake, so CI should: checkout with submodules, use the Nix installer + a binary cache (cachix/magic-nix-cache), run fmt/clippy/test, and add `cargo-deny` for supply-chain hygiene on a money-handling project. cargo-dist can generate the release half of the pipeline.
