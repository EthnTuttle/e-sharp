# ehash Project Guide

ehash is a system for issuing ecash tokens (Cashu) for mining shares using Stratum V2. Miners receive ehash tokens proportional to their contributed work, which can later be redeemed when payouts occur.

**Status tracking**: See the [PioneerHash Roadmap](https://github.com/orgs/PioneerHash/projects/2) project board.

## Repository Structure

```
e#/
├── crates/
│   ├── ehash-core/       # Core types: EhashPubkey, bech32 "hpub" encoding
│   ├── ehash-sv2/        # Sv2 message protocol for JDC↔mint communication
│   ├── ehash-mint/       # Ecash mint daemon for share issuance
│   ├── ehash-dev/        # Development environment orchestrator
│   ├── ehash-cli/        # CLI wallet: quotes, minting, melt, send/receive
│   ├── ehash-tests/      # E2E and integration tests
│   ├── ehash-utils/      # Shared utilities
│   └── portalloc/        # Dynamic port allocation for tests
├── forks/
│   ├── stratum/          # PioneerHash/stratum fork (submodule)
│   ├── sv2-apps/         # PioneerHash/sv2-apps fork (submodule)
│   ├── cdk/              # PioneerHash/cdk fork (submodule)
│   └── mujina/           # PioneerHash/mujina fork (submodule)
├── specs/                # Technical specifications
├── justfile              # Task runner commands
└── flake.nix             # Nix development environment
```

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

# Start dev environment with TUI (recommended)
just dev
```

### Common Commands
```bash
just build          # Build all crates
just build-all      # Build crates + fork binaries
just test           # Run all tests
just dev            # Start dev environment with TUI
just dev-up         # Start dev environment (no TUI)
just dev-down       # Stop environment
just dev-clean      # Clean dev environment data
just sync-forks     # Sync fork submodules to upstream
```

### Using ehash-cli in Dev Environment
After `just dev`, the `ehash` CLI is available in the user pane:
```bash
ehash wallet show              # Display wallet pubkey
ehash quotes list              # List quotes from the mint
ehash mint --all               # Mint tokens from paid quotes
ehash balance                  # Check token balance
ehash send 100                 # Send 100 ehash (outputs token)
ehash receive <token>          # Receive a Cashu token
ehash melt list                # List meltable keysets
ehash melt preview 1000        # Preview melt conversion
ehash melt pay <bolt11>        # Pay Lightning invoice with ehash
```

The dev environment sets `EHASH_WALLET_PATH` automatically.

## Architecture

### ehash JDC as Sub-Pool

ehash is designed around the JDC (Job Declarator Client) acting as a "sub-pool" that issues ehash tokens:

**Pool Mining Mode (normal operation):**
```
[Miners] → [Translator] → [ehash JDC] → [Vanilla Pool] → [Bitcoin Network]
                              ↓
                        ShareReport
                              ↓
                        [ehash-mint]
                              ↑
                    LN/on-chain payments
                   (trigger keyset lifecycle)
```

**Key principles:**
- Pool remains vanilla (no ehash modifications needed)
- JDC handles all ehash logic (hpub mapping, share reporting)
- Works with any Stratum V2 pool
- Keyset lifecycle triggered by LN payments or manual on-chain funding

**Solo Mining Mode (fallback when Pool connection fails):**
```
[Miners] → [Translator] → [ehash JDC] → [Template Provider] → [Bitcoin Network]
                              ↓
                  ShareReport + BlockFoundReport
                     + ChainTipUpdate
                              ↓
                        [ehash-mint]
                   (coinbase-based lifecycle)
```

In solo mode:
- JDC connects to Template Provider directly
- BlockFoundReport sent when blocks found
- ChainTipUpdate sent for confirmation tracking (100 blocks)
- Keyset lifecycle uses coinbase rewards
- Automatic fallback/reconnect when Pool availability changes

### Fork Dependencies
The workspace uses `[patch]` in Cargo.toml to redirect dependencies to local forks:
- **stratum**: Sv2 protocol crates
- **sv2-apps**: JDC and translator binaries (ehash-jdc, ehash-translator)
- **cdk**: Cashu Development Kit (custom payment method support)
- **mujina**: Test miner

## Specifications

Technical specifications are in the `specs/` directory:
- `sv2-messages.md` - Sv2 message protocol (ShareReport, BlockFoundReport, ChainTipUpdate)
- `keyset-lifecycle.md` - Keyset state machine and payout triggers
- `orphan-detection-ldk-melt.md` - Orphan handling and Lightning melt flow

## Testing

```bash
just test              # All unit tests
just test-unit         # Unit tests only (no external deps)
just test-integration  # Integration tests (requires binaries)
just test-smoke        # Smoke tests for ehash-tests crate
```

## Fork Maintenance

Forks are git submodules under `forks/`. They track upstream with minimal changes.

```bash
just sync-forks   # Sync all forks to upstream
```

Branching convention:
- `main`: mirrors upstream
- `ehash-dev`: ehash-specific changes
