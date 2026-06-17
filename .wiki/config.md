---
title: "e# Repo Knowledge Base"
description: "Repo-local knowledge base for the e# (ehash) project: DevOps/deployment tooling plus protocol & integration topics (e.g. LNURL/Lightning payment-receiving)"
created: 2026-05-27
freshness_threshold: 70
---

# Wiki Configuration

## Scope

Repo-local knowledge base for the e# (ehash) project at `/home/ethan/code/e-sharp`. Two areas so far:

### A. DevOps & deployment tooling (Linux)

- **Build & packaging**: building the Rust workspace, Nix flake packaging, static/musl binaries, OCI image builds, reproducible releases.
- **Service management**: running `ehash-mint`, `ehash-jdc`, `ehash-translator`, bitcoind/template-provider, and the LDK Lightning node as managed Linux services (systemd, containers, orchestration).
- **Infrastructure as code**: Nix/NixOS deployment, configuration management, provisioning.
- **Operations**: secrets/key management (Noise authority key, mint seed, LDK keys), backups (SQLite keyset DB, LDK channel state), observability, security hardening.
- **CI/CD**: build, test, and release pipelines for a Rust + Nix project.

### B. Protocol & integration topics

- **Lightning payment-receiving**: how the mint accepts inbound payments from upstream pool providers to fund keyset lifecycle — the existing reusable **BOLT12 offer** path (`cdk-ldk-node`) and adding **LNURL-pay / Lightning Address** as an additional rail for payers that don't support BOLT12.

## Deployment surface (from the repo)

- `ehash-mint` daemon — Sv2 Noise listener (`:34266`), Cashu HTTP API (`:8092`), SQLite DB, optional bitcoind RPC, optional LDK node (`:9735`). Config via TOML with `EHASH_MINT__` env-var overrides (12-factor friendly).
- Companion binaries from forks: `ehash-jdc`, `ehash-translator` (sv2-apps), `sv2-tp`/bitcoind (template provider), `mujina` (test miner).
- Critical state: SQLite keyset-lifecycle DB, LDK channel data (loss = fund loss), secrets.
- Current tooling: `flake.nix` (Nix dev env + `buildRustPackage`), `justfile`, `mprocs.yaml` (dev orchestration), one `docs.yml` CI workflow. No production deploy tooling yet.

## Conventions

- Prefer Nix-native deployment paths where they fit (the project already uses flakes), but document container and systemd alternatives.
- Treat the mint as a **custodial, money-handling daemon**: security hardening, secrets, and backups are first-class concerns, not afterthoughts.
- Cite upstream docs (bitcoind, CDK/Cashu, LDK, systemd, NixOS) over SEO blog spam.
