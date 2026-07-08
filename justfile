# ehash task runner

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
# Log Commands
# ============================================================================

# Export systemd logs for ehash services (default: today, format: short-iso)
logs-export since="today":
    ./scripts/export-logs.sh "{{since}}"

# Tail live logs from all ehash services
logs-tail:
    journalctl --user -u ehash-mint -u ehash-jdc -u ehash-translator -f

# Analyze logs: summary, distribution, issuance, timeline
logs-analyze:
    ./scripts/analyze-logs.sh

# Analyze difficulty ratio distribution
logs-distribution:
    ./scripts/analyze-distribution.sh

# Audit issuance with tranche simulation
logs-issuance:
    ./scripts/analyze-issuance.sh

# Timeline: shares/errors/issuance per hour
logs-timeline:
    ./scripts/analyze-timeline.sh

# ============================================================================
# Android Commands
# ============================================================================

# Build Android debug APK
apk:
    nix-shell -p jdk17 --run "cd mobile/android && JAVA_HOME=\$(dirname \$(dirname \$(readlink -f \$(which java)))) ANDROID_HOME=/home/radio/Android/Sdk ./gradlew assembleDebug"

# Install APK to connected device via ADB
apk-install: apk
    nix-shell -p android-tools --run "adb install -r mobile/android/app/build/outputs/apk/debug/app-debug.apk"

# Pull logcat from connected device (filtered to ehash)
logcat:
    nix-shell -p android-tools --run "adb logcat -s 'EhashApp:*' 'AndroidRuntime:*' '*:E' | grep -i ehash"

# Full logcat (unfiltered)
logcat-all:
    nix-shell -p android-tools --run "adb logcat"

# List connected ADB devices
adb-devices:
    nix-shell -p android-tools --run "adb devices -l"

# Take a screenshot from connected device
screenshot:
    nix-shell -p android-tools --run "adb exec-out screencap -p > /tmp/ehash-screenshot.png && echo 'Saved to /tmp/ehash-screenshot.png'"

# Clear app data on device
apk-clear:
    nix-shell -p android-tools --run "adb shell pm clear com.pioneerhash.ehash"

# Uninstall app from device
apk-uninstall:
    nix-shell -p android-tools --run "adb uninstall com.pioneerhash.ehash"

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

# Install all external binary dependencies (bitcoin-node, sv2-tp, lnd, CLN, mujina)
# Downloads pre-built binaries into ./bin/ and adds them to PATH via shell profile.
# Run once before `just build-all`. Requires: curl, tar, cargo, rustup.
install-deps:
    #!/usr/bin/env bash
    set -euo pipefail

    BITCOIN_VERSION="30.2"
    SV2_TP_VERSION="1.0.5"
    LND_VERSION="0.20.1-beta"
    CLN_VERSION="25.12.1"
    MUJINA_RUST_VERSION="1.88"  # min version required by mujina-miner

    BIN_DIR="$PWD/bin"
    mkdir -p "$BIN_DIR"

    ARCH=$(uname -m)
    OS=$(uname -s)

    if [ "$OS" != "Linux" ]; then
        echo "ERROR: install-deps currently supports Linux only."
        echo "macOS/other: use nix develop, or install deps manually."
        exit 1
    fi

    # Check system library prerequisites
    if ! pkg-config --libs libudev &>/dev/null; then
        echo "ERROR: libudev-dev is required to build mujina-miner."
        echo "Install it with:"
        echo "  sudo apt-get install libudev-dev pkg-config   # Debian/Ubuntu"
        echo "  sudo dnf install systemd-devel pkgconfig      # Fedora/RHEL"
        exit 1
    fi

    case "$ARCH" in
        x86_64)  BITCOIN_SUFFIX="x86_64-linux-gnu" ; LND_SUFFIX="linux-amd64" ; CLN_ARCH="amd64" ;;
        aarch64) BITCOIN_SUFFIX="aarch64-linux-gnu"; LND_SUFFIX="linux-arm64"; CLN_ARCH="arm64" ;;
        *)        echo "ERROR: Unsupported architecture: $ARCH"; exit 1 ;;
    esac

    install_bin() {
        local name="$1" url="$2" strip_components="${3:-1}" subpath="${4:-}"
        echo "  Downloading $name..."
        local tmp
        tmp=$(mktemp -d)
        curl -fsSL "$url" | tar -xz -C "$tmp" --strip-components="$strip_components"
        if [ -n "$subpath" ]; then
            cp "$tmp/$subpath" "$BIN_DIR/$name"
        else
            cp "$tmp/$name" "$BIN_DIR/$name"
        fi
        chmod +x "$BIN_DIR/$name"
        rm -rf "$tmp"
        echo "    → $BIN_DIR/$name"
    }

    # ── bitcoin-node (Official Bitcoin Core with IPC) ──────────────────────
    if [ ! -f "$BIN_DIR/bitcoin-node" ]; then
        echo ""
        echo "Installing bitcoin-node (v$BITCOIN_VERSION)..."
        URL="https://bitcoincore.org/bin/bitcoin-core-${BITCOIN_VERSION}/bitcoin-${BITCOIN_VERSION}-${BITCOIN_SUFFIX}.tar.gz"
        TMP=$(mktemp -d)
        curl -fsSL "$URL" | tar -xz -C "$TMP" --strip-components=1
        # bitcoin-node lives in libexec/, bitcoin-cli in bin/
        if [ -f "$TMP/libexec/bitcoin-node" ]; then
            cp "$TMP/libexec/bitcoin-node" "$BIN_DIR/bitcoin-node"
            chmod +x "$BIN_DIR/bitcoin-node"
            echo "  → $BIN_DIR/bitcoin-node"
        fi
        if [ -f "$TMP/bin/bitcoin-cli" ]; then
            cp "$TMP/bin/bitcoin-cli" "$BIN_DIR/bitcoin-cli"
            chmod +x "$BIN_DIR/bitcoin-cli"
            echo "  → $BIN_DIR/bitcoin-cli"
        fi
        rm -rf "$TMP"
    else
        echo "  ✓ bitcoin-node already installed"
    fi

    # ── sv2-tp (Stratum V2 Template Provider) ────────────────────────────────
    if [ ! -f "$BIN_DIR/sv2-tp" ]; then
        echo ""
        echo "Installing sv2-tp ($SV2_TP_VERSION)..."
        URL="https://github.com/stratum-mining/sv2-tp/releases/download/v${SV2_TP_VERSION}/sv2-tp-${SV2_TP_VERSION}-${BITCOIN_SUFFIX}.tar.gz"
        TMP=$(mktemp -d)
        curl -fsSL "$URL" | tar -xz -C "$TMP" --strip-components=1
        cp "$TMP/bin/sv2-tp" "$BIN_DIR/sv2-tp"
        chmod +x "$BIN_DIR/sv2-tp"
        rm -rf "$TMP"
        echo "  → $BIN_DIR/sv2-tp"
    else
        echo "  ✓ sv2-tp already installed"
    fi

    # ── lnd (Lightning Network Daemon) ───────────────────────────────────────
    if [ ! -f "$BIN_DIR/lnd" ]; then
        echo ""
        echo "Installing lnd (v$LND_VERSION)..."
        URL="https://github.com/lightningnetwork/lnd/releases/download/v${LND_VERSION}/lnd-${LND_SUFFIX}-v${LND_VERSION}.tar.gz"
        TMP=$(mktemp -d)
        curl -fsSL "$URL" | tar -xz -C "$TMP" --strip-components=1
        for bin in lnd lncli; do
            cp "$TMP/$bin" "$BIN_DIR/$bin"
            chmod +x "$BIN_DIR/$bin"
            echo "  → $BIN_DIR/$bin"
        done
        rm -rf "$TMP"
    else
        echo "  ✓ lnd already installed"
    fi

    # ── Core Lightning (for BOLT12 offer payments) ───────────────────────────
    if [ ! -f "$BIN_DIR/lightningd" ]; then
        echo ""
        echo "Installing Core Lightning (v$CLN_VERSION)..."
        # CLN tarball has usr/{bin,libexec,share} layout. lightningd expects
        # its plugins at ../libexec/c-lightning/plugins/ relative to itself,
        # so we install everything under $BIN_DIR/../ (i.e. the repo root).
        URL="https://github.com/ElementsProject/lightning/releases/download/v${CLN_VERSION}/clightning-v${CLN_VERSION}-Ubuntu-22.04-${CLN_ARCH}.tar.xz"
        TMP=$(mktemp -d)
        curl -fsSL "$URL" | tar -xJ -C "$TMP"
        # Find the usr/ prefix inside the tarball
        USR_DIR=$(find "$TMP" -maxdepth 2 -type d -name "usr" | head -1)
        if [ -z "$USR_DIR" ]; then USR_DIR="$TMP"; fi
        # Copy binaries
        for bin in lightningd lightning-cli lightning-hsmtool; do
            SRC=$(find "$USR_DIR/bin" -name "$bin" -type f 2>/dev/null | head -1)
            if [ -n "$SRC" ]; then
                cp "$SRC" "$BIN_DIR/$bin"
                chmod +x "$BIN_DIR/$bin"
                echo "  → $BIN_DIR/$bin"
            fi
        done
        # Copy plugins tree (lightningd looks for ../libexec/ relative to itself)
        REPO_ROOT="$(dirname "$BIN_DIR")"
        if [ -d "$USR_DIR/libexec" ]; then
            cp -r "$USR_DIR/libexec" "$REPO_ROOT/libexec"
            echo "  → $REPO_ROOT/libexec/c-lightning/plugins/"
        fi
        rm -rf "$TMP"
    else
        echo "  ✓ lightningd already installed"
    fi

    # ── mujina-miner (CPU/Bitaxe test miner) ─────────────────────────────────
    if [ ! -f "$BIN_DIR/mujina-minerd" ]; then
        echo ""
        echo "Building mujina-minerd (requires Rust >= $MUJINA_RUST_VERSION)..."
        # Ensure the submodule is initialised
        git submodule update --init forks/mujina

        # Check if we have a new enough Rust toolchain
        CURRENT_RUST=$(rustc --version 2>/dev/null | grep -oP '\d+\.\d+' | head -1 || echo "0.0")
        NEED_RUST=$(echo "$MUJINA_RUST_VERSION" | grep -oP '\d+\.\d+' | head -1)
        if awk "BEGIN{exit !($CURRENT_RUST >= $NEED_RUST)}"; then
            CARGO_CMD="cargo"
        else
            echo "  Current Rust $CURRENT_RUST < $MUJINA_RUST_VERSION, using rustup to install $MUJINA_RUST_VERSION..."
            rustup toolchain install "$MUJINA_RUST_VERSION" --profile minimal
            CARGO_CMD="cargo +$MUJINA_RUST_VERSION"
        fi

        (cd forks/mujina && $CARGO_CMD build -p mujina-miner --release 2>&1)
        cp forks/mujina/target/release/mujina-minerd "$BIN_DIR/mujina-minerd"
        chmod +x "$BIN_DIR/mujina-minerd"
        echo "  → $BIN_DIR/mujina-minerd"
    else
        echo "  ✓ mujina-minerd already installed"
    fi

    echo ""
    echo "All external dependencies installed in $BIN_DIR/"
    echo ""
    echo "Add to PATH (add to your ~/.bashrc or ~/.zshrc):"
    echo "  export PATH=\"$BIN_DIR:\$PATH\""
    echo ""
    echo "Or for this session only:"
    echo "  export PATH=\"$BIN_DIR:\$PATH\""
    echo ""
    echo "Then run: just build-all"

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
    check_cmd bitcoin-node
    check_cmd sv2-tp
    check_cmd lnd
    check_cmd lightningd
    check_cmd mujina-minerd
    check_cmd cargo
    check_cmd rustc

    echo ""
    echo "Built binaries (run 'just build-all' if missing):"
    check_cmd ehash-jdc
    check_cmd ehash-translator
    check_cmd pool_sv2
    check_cmd jd_server
    check_cmd ehash-mint
    check_cmd ehash-dev

    echo ""
    if [ $MISSING -eq 0 ]; then
        echo "All dependencies available! Run 'just dev-up' to start."
    else
        echo "Missing dependencies. Run: just install-deps"
        echo "Then add ./bin/ to PATH and run: just build-all"
        exit 1
    fi
