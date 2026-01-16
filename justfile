# ehash task runner
# All commands assume you're in `nix develop` shell (or using direnv)

set dotenv-load := false

# Default recipe - show available commands
default:
    @just --list

# ============================================================================
# Build Commands
# ============================================================================

# Build all ehash crates
build:
    cargo build --workspace

# Build all ehash crates in release mode
build-release:
    cargo build --workspace --release

# Build everything (including sv2 apps from source, if needed)
build-all: build-release
    @echo "All ehash binaries built"

# ============================================================================
# Development Environment Commands
# ============================================================================

# Start local dev environment
dev-up:
    @echo "Checking for required binaries..."
    @which bitcoind >/dev/null || (echo "ERROR: bitcoind not found. Run inside 'nix develop' shell." && exit 1)
    @which translator_sv2 >/dev/null || (echo "ERROR: translator_sv2 not found. Run inside 'nix develop' shell." && exit 1)
    @which pool_sv2 >/dev/null || (echo "ERROR: pool_sv2 not found. Run inside 'nix develop' shell." && exit 1)
    @which sv2-tp >/dev/null || (echo "ERROR: sv2-tp not found. Run inside 'nix develop' shell." && exit 1)
    @echo "All binaries found. Starting dev environment..."
    cargo run -p ehash-dev --release -- up

# Stop local dev environment
dev-down:
    cargo run -p ehash-dev --release -- down

# Check dev environment status
dev-status:
    cargo run -p ehash-dev --release -- status

# View dev environment logs
dev-logs:
    cargo run -p ehash-dev --release -- logs

# Generate blocks in dev environment
dev-fund count="10":
    cargo run -p ehash-dev --release -- fund --blocks {{count}}

# Clean dev environment data
dev-clean:
    cargo run -p ehash-dev --release -- clean
    rm -rf .ehash-dev

# ============================================================================
# Test Commands
# ============================================================================

# Run all unit tests
test:
    cargo test --workspace

# Run unit tests (no external binaries needed)
test-unit:
    cargo test --workspace -- --skip integration

# Run integration tests (requires external binaries from nix shell)
test-integration:
    cargo test --workspace -- --ignored

# Run smoke tests for ehash-tests crate
test-smoke:
    cargo test -p ehash-tests -- --ignored

# ============================================================================
# Code Quality Commands
# ============================================================================

# Run clippy lints
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Format code
fmt:
    cargo fmt --all

# Check formatting
fmt-check:
    cargo fmt --all -- --check

# Run full CI check locally
ci: fmt-check lint test

# ============================================================================
# Utility Commands
# ============================================================================

# Clean all build artifacts
clean:
    cargo clean

# Generate documentation
docs:
    cargo doc --workspace --no-deps --open

# Sync all forks with upstream
sync-forks:
    ./scripts/sync-forks.sh

# Show all binary paths
which-bins:
    @echo "Binary locations:"
    @echo "  bitcoind:       $(which bitcoind 2>/dev/null || echo 'not found')"
    @echo "  translator_sv2: $(which translator_sv2 2>/dev/null || echo 'not found')"
    @echo "  jd_client_sv2:  $(which jd_client_sv2 2>/dev/null || echo 'not found')"
    @echo "  pool_sv2:       $(which pool_sv2 2>/dev/null || echo 'not found')"
    @echo "  sv2-tp:         $(which sv2-tp 2>/dev/null || echo 'not found')"

# Check if all dependencies are available
check-deps:
    #!/usr/bin/env bash
    set -euo pipefail

    echo "Checking dependencies..."
    MISSING=0

    check_cmd() {
        if command -v "$1" &> /dev/null; then
            echo "  ✓ $1"
        else
            echo "  ✗ $1: NOT FOUND"
            MISSING=1
        fi
    }

    echo ""
    echo "Required binaries:"
    check_cmd bitcoind
    check_cmd cargo
    check_cmd rustc
    check_cmd translator_sv2
    check_cmd jd_client_sv2
    check_cmd pool_sv2
    check_cmd sv2-tp

    echo ""
    if [ $MISSING -eq 0 ]; then
        echo "All dependencies available! Run 'just dev-up' to start."
    else
        echo "Missing dependencies. Make sure you're in 'nix develop' shell."
        echo "Run: nix develop"
        exit 1
    fi
