---
title: "cargo-dist (dist) — Rust release pipelines (official book)"
source: "https://axodotdev.github.io/cargo-dist/book/"
type: articles
ingested: 2026-05-27
tags: [rust, cargo-dist, ci-cd, releases, packaging, github-actions]
summary: "Official docs for cargo-dist/dist, the leading Rust release tool. Generates tarballs, checksums, installers, and a GitHub Actions release pipeline triggered by version tags."
credibility: high
---

# cargo-dist — Rust release pipelines

Official documentation. Lowest-effort path from e#'s current "just a justfile" to real CD.

## Key findings

- Produces tarballs/zips, checksums, a machine-readable `dist-manifest.json`, and installers (curl|sh shell script, PowerShell, npm, Homebrew, MSI, self-updater).
- **Generates its own GitHub Actions `release.yml`** implementing a 5-stage pipeline: plan → build → host → publish → announce, triggered by pushing a `vX.Y.Z` tag.
- Config lives in `[workspace.metadata.dist]` in `Cargo.toml` or a `dist-workspace.toml`; key sections `targets`, `installers`, `ci`. Set up/migrate via `dist init --yes` (idempotent).
- Cross-compiling to Linux uses **cargo-zigbuild** (cargo-xwin for Windows). Supports **recursive tarballs** (`recursive-tarballs = true`) that include submodule contents, and registry mirrors for installer fallback.
- `dist build` / `dist plan` run the **same logic locally** as CI — no Docker required; output is a tarball you drop next to a systemd unit.

## Relevance to e#

Best fit if e# wants binary tarballs + auto-generated CI without containerizing. Caveat: the deployment bundle is multi-binary (`ehash-mint`, `ehash-jdc`, `ehash-translator`) plus non-Cargo companions (`bitcoind`, `sv2-tp`) — those fall outside cargo-dist's Cargo-target model and need extra-artifact handling. e#'s `forks/` git submodules make the recursive-tarball behavior directly relevant.
