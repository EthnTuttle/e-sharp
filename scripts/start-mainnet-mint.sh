#!/usr/bin/env bash
# Start ehash-mint on mainnet with secrets from OS keyring + bitcoind cookie auth.
#
# Prerequisites:
#   1. bitcoind running and synced (systemctl --user status bitcoind)
#   2. Keys generated (scripts/gen-mainnet-keys.sh)
#   3. ehash-mint binary built (cargo build --release -p ehash-mint)
#
# This script:
#   - Verifies bitcoind is synced (IBD complete)
#   - Reads secrets from OS keyring
#   - Reads bitcoind cookie file for RPC auth
#   - Exports env vars and exec's ehash-mint
#
# The process inherits these env vars; they never touch disk or cmdline args.

set -euo pipefail

BITCOIN_DATADIR="$HOME/.local/share/bitcoin"
COOKIE_FILE="$BITCOIN_DATADIR/.cookie"
CONFIG_FILE="$HOME/.local/share/ehash-mint/mainnet/config.toml"
KEYRING_SERVICE="ehash-mint-mainnet"
BITCOIN_CLI="/nix/store/wjhi0qih18rp4walq3k8qlx7ymnn9p29-bitcoin-core-ipc-31.0/bin/bitcoin-cli"

# --- Preflight: bitcoind sync check ---

echo "Checking bitcoind sync status..."

if ! systemctl --user is-active bitcoind &>/dev/null; then
    echo "ERROR: bitcoind is not running."
    echo "  Start with: systemctl --user start bitcoind"
    exit 1
fi

# Poll getblockchaininfo for IBD completion
IBD=$($BITCOIN_CLI -datadir="$BITCOIN_DATADIR" getblockchaininfo 2>/dev/null | jq -r '.initialblockdownload')
if [ "$IBD" = "true" ]; then
    PROGRESS=$($BITCOIN_CLI -datadir="$BITCOIN_DATADIR" getblockchaininfo | jq -r '.verificationprogress')
    HEADERS=$($BITCOIN_CLI -datadir="$BITCOIN_DATADIR" getblockchaininfo | jq -r '.headers')
    BLOCKS=$($BITCOIN_CLI -datadir="$BITCOIN_DATADIR" getblockchaininfo | jq -r '.blocks')
    echo "ERROR: bitcoind is still syncing (IBD in progress)."
    echo "  Progress: $(echo "$PROGRESS * 100" | bc -l | head -c 6)%"
    echo "  Blocks: $BLOCKS / $HEADERS"
    echo ""
    echo "Wait for IBD to complete before starting the mint."
    echo "Monitor with:"
    echo "  watch -n 30 '$BITCOIN_CLI -datadir=$BITCOIN_DATADIR getblockchaininfo | jq \"{blocks, headers, verificationprogress}\"'"
    exit 1
fi

echo "✓ bitcoind synced"

# --- Read bitcoind cookie ---

if [ ! -f "$COOKIE_FILE" ]; then
    echo "ERROR: Cookie file not found at $COOKIE_FILE"
    echo "  Is bitcoind running with -datadir=$BITCOIN_DATADIR?"
    exit 1
fi

# Cookie format: __cookie__:random_hex_password
COOKIE_CONTENTS=$(cat "$COOKIE_FILE")
RPC_USER=$(echo "$COOKIE_CONTENTS" | cut -d: -f1)
RPC_PASSWORD=$(echo "$COOKIE_CONTENTS" | cut -d: -f2)

echo "✓ bitcoind cookie read"

# --- Read secrets from keyring ---

echo "Reading secrets from OS keyring..."

AUTHORITY_SECRET_KEY=$(secret-tool lookup service "$KEYRING_SERVICE" attribute "authority_secret_key" 2>/dev/null) || {
    echo "ERROR: authority_secret_key not found in keyring."
    echo "  Run: scripts/gen-mainnet-keys.sh"
    exit 1
}

AUTHORITY_PUBLIC_KEY=$(secret-tool lookup service "$KEYRING_SERVICE" attribute "authority_public_key" 2>/dev/null) || {
    echo "ERROR: authority_public_key not found in keyring."
    echo "  Run: scripts/gen-mainnet-keys.sh"
    exit 1
}

MINT_SEED=$(secret-tool lookup service "$KEYRING_SERVICE" attribute "mint_seed" 2>/dev/null) || {
    echo "ERROR: mint_seed not found in keyring."
    echo "  Run: scripts/gen-mainnet-keys.sh"
    exit 1
}

echo "✓ secrets loaded from keyring"

# --- Export environment and start ---

export EHASH_MINT__SV2__AUTHORITY_SECRET_KEY="$AUTHORITY_SECRET_KEY"
export EHASH_MINT__SV2__AUTHORITY_PUBLIC_KEY="$AUTHORITY_PUBLIC_KEY"
export EHASH_MINT__MINT__MINT_SEED="$MINT_SEED"
export EHASH_MINT__BITCOIN_RPC__USER="$RPC_USER"
export EHASH_MINT__BITCOIN_RPC__PASSWORD="$RPC_PASSWORD"

echo ""
echo "Starting ehash-mint (mainnet)..."
echo "  Config: $CONFIG_FILE"
echo "  LDK storage: $(grep storage_dir "$CONFIG_FILE" | awk -F'"' '{print $2}')"
echo "  Sv2 listen: :34266"
echo "  HTTP API: 127.0.0.1:8092"
echo "  LDK P2P: :9735"
echo ""
echo "Stop with Ctrl+C (SIGTERM → graceful LDK shutdown)"
echo ""

# exec replaces this shell — secrets are only in the process environment,
# never written to disk, never visible in /proc/*/cmdline.
exec "$HOME/code/e#/target/release/ehash-mint" --config "$CONFIG_FILE"
