# ehash Project Guide

## Overview

ehash is a system for issuing ecash tokens (Cashu) for mining shares using Stratum V2. Miners receive ehash tokens proportional to their contributed work, which can later be redeemed when payouts occur.

## Repository Structure

```
e#/
├── crates/
│   ├── ehash-core/       # Core types: EhashPubkey, bech32 "hpub" encoding
│   ├── ehash-mint/       # Ecash mint daemon for share issuance
│   ├── ehash-dev/        # Development environment orchestrator
│   ├── ehash-cli/        # CLI tools (extends cdk-cli)
│   ├── ehash-utils/      # Shared utilities
│   └── portalloc/        # Dynamic port allocation for tests
├── forks/
│   ├── stratum/          # PioneerHash/stratum fork (submodule)
│   ├── sv2-apps/         # PioneerHash/sv2-apps fork (submodule)
│   └── cdk/              # PioneerHash/cdk fork (submodule)
├── justfile              # Task runner commands
├── flake.nix             # Nix development environment
└── ROADMAP.md            # Detailed phase planning
```

## Key Crates

### ehash-core
Core types and utilities:
- `EhashPubkey`: 33-byte compressed secp256k1 public key
- Bech32 "hpub" encoding/decoding (`hpub1...`)
- Username parsing: `hpub1<bech32>.workername` format

### ehash-mint
Ecash mint daemon that:
1. Listens for Sv2 connections from JDC (Noise protocol)
2. Receives `EhashShareReport` messages with share data
3. Creates pre-paid ecash quotes for valid shares
4. Serves standard Cashu HTTP API for token operations

**Key files:**
- `src/sv2/messages.rs` - `EhashShareReport` message type using binary_sv2
- `src/sv2/listener.rs` - TCP listener for JDC connections
- `src/mint/amount.rs` - Token amount calculation
- `src/mint/quote.rs` - Quote management

**Amount formula:**
```
amount = (share_difficulty / network_difficulty) * base_reward * multiplier
```
Where `multiplier` is `block_bonus_multiplier` if a block was found, otherwise 1.

### ehash-dev
Development environment manager (devimint-style):
- Orchestrates: bitcoind, pool, JDS, JDC, translator, mujina miner
- Commands: `ehash-dev up`, `down`, `logs`, `fund`
- Dynamic port allocation to avoid conflicts

## Development

### Prerequisites
- Nix with flakes enabled (recommended) OR
- Rust 1.85+, bitcoind, sv2-apps binaries

### Quick Start
```bash
# Enter nix shell (handles all dependencies)
nix develop

# Or use direnv
direnv allow

# Build everything
just build

# Run tests
just test

# Start dev environment
just dev-up
```

### Common Commands
```bash
just build          # Build all crates
just test           # Run all tests
just check          # Cargo check
just dev-up         # Start ehash-dev environment
just dev-down       # Stop environment
just sync-forks     # Sync fork submodules to upstream
```

## Architecture

### Share Flow
```
[SV1 Miner] ---> [Translator] ---> [JDC] ---> [Pool]
                                    |
                                    v
                              [ehash-mint]
                                    |
                              (Cashu HTTP API)
                                    |
                              [Miner Wallet]
```

### EhashShareReport Message
Sent from JDC to ehash-mint over Sv2:
- `pubkey`: 33-byte compressed secp256k1 (miner's ehash pubkey)
- `share_hash`: 32-byte U256 (unique share identifier)
- `share_difficulty`: u64 (scaled by 1e9)
- `network_difficulty`: u64 (scaled by 1e9)
- `block_found`: bool
- `timestamp`: u64 (unix timestamp)
- `channel_id`: u32

### Fork Dependencies
The workspace uses `[patch]` in Cargo.toml to redirect all stratum git dependencies to local forks. This ensures consistent types across all crates.

## Current Status

See `ROADMAP.md` for detailed phase planning.

**Completed:**
- ehash-core with EhashPubkey and hpub encoding
- ehash-mint daemon structure with Sv2 listener
- ehash-dev environment orchestration
- Simplified fork maintenance (user_identity instead of TLV)

**In Progress:**
- CDK integration for actual ecash minting
- Sv2 Noise protocol for mint listener
- Keyset lifecycle management

## Testing

```bash
# Unit tests
cargo test -p ehash-mint
cargo test -p ehash-core

# All workspace tests
cargo test --workspace

# Integration tests (requires ehash-dev running)
just test-integration
```

## Fork Maintenance

Forks are git submodules under `forks/`. They track upstream with minimal changes.

```bash
# Sync all forks to upstream
just sync-forks

# Or manually
cd forks/stratum && git fetch upstream && git merge upstream/main
```

Branching convention:
- `main`: mirrors upstream
- `ehash-dev`: ehash-specific changes
