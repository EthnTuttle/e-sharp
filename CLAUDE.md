## Overview

This document outlines the approach for implementing an "ehash" system.

The implementation involves forking three upstream repositories (`stratum-mining/stratum`, `stratum-mining/sv2-apps`, and `cashubtc/cdk`) and maintaining them until a formal spec proposal is finalized and potentially merged upstream to both Sv2 and Cashu protocols.

## Forked Repositories

Maintain three forks under `ehash-org` (name TBD) for modifications. Each fork includes:
- Remotes for upstream syncing.
- Branching: `main` mirrors upstream; `ehash-dev` for ehash changes; feature branches for specific work.
- Minimal, isolated changes (e.g., via Cargo features) to facilitate future upstream PRs.
- Weekly sync via GitHub Actions or other automation

### 1. ehash-org/stratum-fork (from stratum-mining/stratum)
- **Focus**: Extend low-level SV2 crates for ecash-related messages 
- **Extensions**: New crate `ehash-extensions` depending on CDK's `cashu` for handlers.

### 2. ehash-org/sv2-apps-fork (from stratum-mining/sv2-apps)
- **Focus**: Modify apps like `pool` and `jdc` to integrate ecash minting allowing downstream sv2 ehash mining channels. Modify `tproxy` and `jdc` to have upstream ehash mining channels.
- **Extensions**: New app crate `ehash-mint` wrapping `pool` and `jdc` with CDK's `cdk-axum` for ecash API.

### 3. ehash-org/cdk-fork (from cashubtc/cdk)
- **Focus**: Add mining-specific ecash features 
- **Extensions**: New backend crate `cdk-sv2` for Stratum compatibility.

## Main Integration Repository: ehash-org/e#

A Rust workspace that orchestrates the ehash system using git dependencies on the forks. Avoids monorepo bloat by treating forks as external deps.

### Directory Structure

```
e#/
├── .github/
│   ├── workflows/          # CI/CD YAML files (build, test, dev-env checks)
│   └── ISSUE_TEMPLATE/     # Templates for bugs/features
├── crates/
│   ├── ehash-core/         # Core logic: Integrates stratum + cdk for ehash 
│   ├── ehash-pool/         # Ecash-enabled mining pool app
|   ├── ehash-jdc/          # Ecash mint or proxy as a Sv2 JDC
│   ├── ehash-translator/   # Sv1 to Sv2 translator that uses ehash mining 
│   ├── ehash-cli/          # CLI for managing ehash setups (extends cdk-cli)
│   ├── ehash-dev/          # Devimint-like crate: Spins up local env for dev/testing
│   ├── ehash-tests/        # Shared integration tests (uses ehash-dev for env setup)
│   └── ehash-utils/        # Utilities (e.g., config, logging, metrics)
├── docs/
│   ├── architecture.md     # High-level diagrams (use Mermaid or Draw.io)
│   └── api.md              # Generated API docs
├── scripts/
│   └── sync-forks.sh       # Bash script to sync all forks
├── Cargo.toml              # Workspace config with git deps on forks
├── rust-toolchain.toml     # Pin MSRV (e.g., 1.85.0 to match sv2-apps)
├── justfile                # Task runner (e.g., just dev-up, just test-integration)
├── flake.nix               # Nix for reproducible dev envs (inspired by cdk)
├── README.md               # Overview, setup, roadmap (includes ehash-dev usage)
├── DEVELOPMENT.md          # Dev guide: setup, contributing, testing with ehash-dev
├── CHANGELOG.md            # Semantic releases
└── LICENSE                 # MIT/Apache dual, matching upstreams
```

### Key Components

- **Cargo.toml**: Git dependencies on forks (e.g., `stratum-core = { git = "https://github.com/ehash-org/stratum-fork", branch = "ehash-dev" }`).
- **ehash-dev Crate**: Inspired by Fedimint's devimint. Handles local environment orchestration:
  - Async process management for regtest Bitcoin, Lightning (e.g., CLN/LDK), ehash-pool, miner, and CDK mint.
  - CLI commands: `ehash-dev up`, `down`, `logs`, `fund`.
  - Used for integration tests and dev setups.
- **justfile**: Tasks like `just dev-up` for productivity.
- **docs/**: mdBook site for architecture and API.

## Development Workflow and Tools

- **Version Control**: GitHub Flow with PRs, branch protection, and squash merges.
- **Task Management**: GitHub Projects board.
- **CI/CD (GitHub Actions)**:
  - Build/test/lint on push/PR.
  - Dev-env job using `ehash-dev`.
  - Weekly fork sync.
- **Testing**:
  - Unit per crate.
  - Integration/E2E via `ehash-dev` (e.g., simulate payouts in regtest).
  - Fuzzing extended from upstream.
- **Infrastructure & Reliability**:
  - Retries and fault-tolerant storage (Redb/Postgres).
  - Monitoring with Prometheus metrics.
- **Collaboration**:
  - DEVELOPMENT.md for setup (including external deps like bitcoind).
  - Semantic releases with conventional commits.

## Roadmap Phases

1. **PoC (1-2 months)**: Basic integrations in forks; minimal `ehash-dev` and pool.
2. **Alpha (3-6 months)**: Full features, tests; testnet deployment.
3. **Spec Proposal**: Draft in docs; submit to upstreams (e.g., NUT extension for Cashu, subprotocol for SV2).
4. **Maintenance**: Continue forks if no merge