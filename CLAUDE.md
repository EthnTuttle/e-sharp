# ehash Project Guide

## Overview

ehash is a system for issuing ecash tokens (Cashu) for mining shares using Stratum V2. Miners receive ehash tokens proportional to their contributed work, which can later be redeemed when payouts occur.

## Repository Structure

```
e#/
├── crates/
│   ├── ehash-core/       # Core types: EhashPubkey, bech32 "hpub" encoding
│   ├── ehash-sv2/        # Sv2 message protocol for JDC↔mint communication
│   ├── ehash-mint/       # Ecash mint daemon for share issuance
│   ├── ehash-dev/        # Development environment orchestrator
│   ├── ehash-cli/        # CLI wallet: quote queries, token minting, balance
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

### ehash-sv2
Sv2 message protocol for JDC-to-mint communication:
- `ShareReport` (0x00): Regular share submission (73 bytes)
- `BlockFoundReport` (0x01): Share that found a block (73 bytes)
- Fire-and-forget design: JDC sends, mint processes, no ack/error
- Extension type: 0x0100

**Wire format (both message types):**
```
+-------------------+--------+------------------------------------------+
| Field             | Bytes  | Description                              |
+-------------------+--------+------------------------------------------+
| pubkey            | 33     | Miner's compressed secp256k1 pubkey      |
| share_hash        | 32     | SHA256d hash of the share (deduplication)|
| difficulty_ratio  | 8      | share_difficulty / network_difficulty    |
+-------------------+--------+------------------------------------------+
| Total             | 73     |                                          |
+-------------------+--------+------------------------------------------+
```

### ehash-mint
Ecash mint daemon that:
1. Listens for Sv2 connections from JDC (Noise protocol)
2. Receives ShareReport/BlockFoundReport messages
3. Creates pre-paid ecash quotes for valid shares
4. Serves standard Cashu HTTP API for token operations

**Key files:**
- `src/sv2/listener.rs` - TCP listener for JDC connections
- `src/sv2/noise_listener.rs` - Noise-encrypted Sv2 listener
- `src/mint/amount.rs` - Token amount calculation
- `src/mint/quote.rs` - Quote management

**Amount formula:**
```
amount = difficulty_ratio * base_reward * multiplier
```
Where:
- `difficulty_ratio` = share_difficulty / network_difficulty (pre-computed by JDC)
- `multiplier` = `block_bonus_multiplier` if block found, otherwise 1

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
just dev            # Start dev environment with TUI (recommended)
just dev-up         # Start ehash-dev environment (no TUI)
just dev-down       # Stop environment
just sync-forks     # Sync fork submodules to upstream
```

### Using ehash-cli in Dev Environment
After `just dev`, the `ehash` CLI is available in the user pane:
```bash
# Check wallet (auto-created by ehash-dev)
ehash --wallet-path .ehash-dev/wallet.json wallet show

# List quotes from the mint
ehash --wallet-path .ehash-dev/wallet.json quotes list

# Mint tokens from paid quotes
ehash --wallet-path .ehash-dev/wallet.json mint --all

# Check balance
ehash --wallet-path .ehash-dev/wallet.json balance
```

Note: The dev environment sets `EHASH_WALLET_PATH` automatically in mprocs, so you can omit `--wallet-path` in the user pane.

## Architecture

### Share Flow
```
[SV1 Miner] ---> [Translator] ---> [JDC] ---> [Pool]
                                    |
                                    v (async channel, non-blocking)
                              [ehash-mint task]
                                    |
                              (Noise TCP)
                                    v
                              [ehash-mint daemon]
                                    |
                              (Cashu HTTP API)
                                    |
                              [Miner Wallet]
```

### JDC ehash Integration

**Non-blocking design:**
1. Share validation happens on hot path
2. Share data sent through async channel (bounded, 10k capacity)
3. Dedicated task handles Noise connection to mint
4. If channel full, share report dropped (share already validated by pool)

**Key components in JDC:**
- `ehash_mint/mod.rs` - Client, pubkey store, share report types
- `EhashPubkeyStore` - Maps (downstream_id, channel_id) → EhashPubkey
- `ShareReportData` - Internal representation: pubkey + hash + ratio + block_found

### Fork Dependencies
The workspace uses `[patch]` in Cargo.toml to redirect git dependencies to local forks:
- **stratum**: All sv2 crates patched to `forks/stratum`
- **sv2-apps**: JDC and translator binaries built from `forks/sv2-apps/miner-apps/`
- **cdk**: All Cashu crates patched to `forks/cdk` (ehash-dev branch with custom payment method support)
- **mujina**: Test miner from `forks/mujina`

This ensures consistent types across all crates and allows local development of fork changes.

### Fork Binary Resolution
The `ehash-dev` crate's `find_binary()` function searches for binaries in this order:
1. `forks/sv2-apps/miner-apps/target/release/{name}` (fork release builds)
2. `target/release/{name}` (workspace release builds)
3. `forks/sv2-apps/miner-apps/target/debug/{name}` (fork debug builds)
4. `target/debug/{name}` (workspace debug builds)
5. PATH lookup via `which`

This prioritizes locally-built fork binaries over nix-provided ones, ensuring test runs use the latest fork changes.

## Current Status

See `ROADMAP.md` for detailed phase planning.

**Completed:**
- ehash-core with EhashPubkey and hpub encoding
- ehash-sv2 message protocol (simplified, fire-and-forget)
- ehash-mint daemon with Sv2 listener, CDK integration, and quote management
- ehash-dev environment orchestration with deterministic wallet
- JDC ehash_mint module with async channel design and Noise connection
- Simplified fork maintenance (user_identity instead of TLV)
- NUT-28 quote discovery endpoint with Schnorr authentication
- ehash-cli wallet with quote queries, token redemption, and melt commands
- Bitcoin RPC module for orphan detection (`crates/ehash-mint/src/bitcoin/`)
- LDK Lightning integration (`crates/ehash-mint/src/ldk/`)
- ChainTipUpdate Sv2 message for block tracking
- `ehash melt` CLI command (list, preview, pay subcommands)

**In Progress:**
- E2E integration tests: mine shares -> query quotes -> redeem -> verify balance
- LDK payment routing for melt payouts

**Known Issues:**
- E2E test blocked by mujina `--force-rate` job_id mismatch (see ROADMAP.md)

## Testing

```bash
# Unit tests
cargo test -p ehash-sv2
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
