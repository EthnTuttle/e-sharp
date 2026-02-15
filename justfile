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

# Build everything (including sv2 apps from forks)
build-all:
    #!/usr/bin/env bash
    set -euo pipefail
    
    echo "Building ehash workspace..."
    cargo build --workspace --release
    
    echo ""
    echo "Building sv2-apps (pool with developer_mode)..."
    # Build pool with developer_mode feature for testing with simulated miners
    cargo build --release --manifest-path forks/sv2-apps/pool-apps/Cargo.toml -p pool_sv2 --features developer_mode
    cp -f forks/sv2-apps/pool-apps/target/release/pool_sv2 target/release/
    
    echo ""
    echo "Building sv2-apps (jd-server)..."
    cargo build --release --manifest-path forks/sv2-apps/pool-apps/jd-server/Cargo.toml
    cp -f forks/sv2-apps/pool-apps/jd-server/target/release/jd_server target/release/
    
    echo ""
    echo "Building sv2-apps (miner-apps: ehash-jdc, ehash-translator with developer_mode)..."
    # Build ehash-translator and ehash-jdc with developer_mode feature for testing with simulated miners
    cargo build --release --manifest-path forks/sv2-apps/miner-apps/Cargo.toml -p translator_sv2 --features developer_mode
    cargo build --release --manifest-path forks/sv2-apps/miner-apps/Cargo.toml -p jd_client_sv2 --features developer_mode
    cp -f forks/sv2-apps/miner-apps/target/release/ehash-jdc target/release/
    cp -f forks/sv2-apps/miner-apps/target/release/ehash-translator target/release/
    
    echo ""
    echo "All binaries built successfully!"
    ls -la target/release/{ehash-mint,ehash-dev,ehash-jdc,ehash-translator,pool_sv2,jd_server} 2>/dev/null || true

# ============================================================================
# Development Environment Commands
# ============================================================================

# Build all daemons needed for dev environment
dev-build:
    #!/usr/bin/env bash
    set -euo pipefail
    echo "Building ehash workspace (ehash-dev, ehash-mint, ehash-cli)..."
    cargo build --release -p ehash-dev -p ehash-mint -p ehash-cli
    
    echo "Building sv2-apps (pool with developer_mode)..."
    # Build pool with developer_mode feature for testing with simulated miners
    cargo build --release --manifest-path forks/sv2-apps/pool-apps/Cargo.toml -p pool_sv2 --features developer_mode
    cp -f forks/sv2-apps/pool-apps/target/release/pool_sv2 target/release/
    
    echo "Building sv2-apps (jd-server)..."
    cargo build --release --manifest-path forks/sv2-apps/pool-apps/jd-server/Cargo.toml
    cp -f forks/sv2-apps/pool-apps/jd-server/target/release/jd_server target/release/
    
    echo "Building sv2-apps (miner-apps: ehash-jdc, ehash-translator with developer_mode)..."
    # Build ehash-translator and ehash-jdc with developer_mode feature for testing with simulated miners
    cargo build --release --manifest-path forks/sv2-apps/miner-apps/Cargo.toml -p translator_sv2 --features developer_mode
    cargo build --release --manifest-path forks/sv2-apps/miner-apps/Cargo.toml -p jd_client_sv2 --features developer_mode
    cp -f forks/sv2-apps/miner-apps/target/release/ehash-jdc target/release/
    cp -f forks/sv2-apps/miner-apps/target/release/ehash-translator target/release/
    
    echo "All daemons built."

# Start dev environment with TUI (recommended)
dev: dev-build
    @echo ""
    @echo "Starting ehash development environment..."
    @echo ""
    @echo "Panes:"
    @echo "  [user]            - Interactive shell (btc, fund commands)"
    @echo "  [ehash-dev]       - Orchestrator logs"
    @echo "  [bitcoind, etc.]  - Individual service logs"
    @echo ""
    @echo "Keys:"
    @echo "  Up/Down or j/k    - Switch between panes"
    @echo "  q                 - Quit (stops all services)"
    @echo ""
    mprocs

# Start dev environment without TUI (logs to files)
dev-up: dev-build
    ehash-dev up

# Stop dev environment
dev-down:
    ehash-dev down

# Check dev environment status
dev-status:
    ehash-dev status

# Generate blocks
dev-fund count="10":
    ehash-dev fund --blocks {{count}}

# Clean dev environment data
dev-clean:
    ehash-dev clean
    rm -rf .ehash-dev

# Gracefully stop any running processes (SIGTERM then SIGKILL after 3s)
dev-stop:
    ./scripts/cleanup.sh

# Force kill all processes immediately (SIGKILL)
dev-kill:
    ./scripts/cleanup.sh --force

# Force kill processes and remove all data (fresh start)
dev-nuke:
    ./scripts/cleanup.sh --force --data

# View logs (when not using mprocs)
dev-logs service="":
    #!/usr/bin/env bash
    if [ -z "{{service}}" ]; then
        echo "Log files in .ehash-dev/logs/:"
        ls -la .ehash-dev/logs/*.log 2>/dev/null || echo "No log files found."
    else
        tail -f .ehash-dev/logs/{{service}}.log
    fi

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
