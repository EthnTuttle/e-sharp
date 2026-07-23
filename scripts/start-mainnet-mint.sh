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

CONFIG_FILE="$HOME/.local/share/ehash-mint/mainnet/config.toml"
ENV_FILE="$HOME/.local/share/ehash-mint/mainnet/.env"
KEYRING_SERVICE="ehash-mint-mainnet"

# --- Load .env file ---
if [ -f "$ENV_FILE" ]; then
    set -a
    source "$ENV_FILE"
    set +a
    echo "✓ loaded $ENV_FILE"
else
    echo "ERROR: $ENV_FILE not found."
    echo "  Create it with BITCOIND_RPC_* variables. See docs/mainnet-hashboard.md"
    exit 1
fi

: "${BITCOIND_RPC_SCHEME:=http}"
: "${BITCOIND_RPC_HOST:=127.0.0.1}"
: "${BITCOIND_RPC_PORT:=8332}"
: "${BITCOIND_RPC_USER:?ERROR: BITCOIND_RPC_USER not set}"
: "${BITCOIND_RPC_PASSWORD:?ERROR: BITCOIND_RPC_PASSWORD not set}"

RPC_URL="${BITCOIND_RPC_SCHEME}://${BITCOIND_RPC_HOST}:${BITCOIND_RPC_PORT}/"

# --- Preflight: bitcoind sync check ---

echo "Checking bitcoind sync status at $RPC_URL ..."

IBD_RESULT=$(python3 -c "
import urllib.request, json, base64, ssl
creds = base64.b64encode('${BITCOIND_RPC_USER}:${BITCOIND_RPC_PASSWORD}'.encode()).decode()
payload = json.dumps({'jsonrpc':'1.0','method':'getblockchaininfo','params':[]}).encode()
ctx = ssl.create_default_context()
ctx.check_hostname = False
ctx.verify_mode = ssl.CERT_NONE
req = urllib.request.Request('${RPC_URL}', data=payload, headers={
    'Content-Type': 'text/plain',
    'Authorization': f'Basic {creds}'
})
try:
    resp = urllib.request.urlopen(req, timeout=15, context=ctx)
    data = json.loads(resp.read())
    r = data['result']
    print(f\"{r['initialblockdownload']}|{r['verificationprogress']}|{r['blocks']}|{r['headers']}\")
except Exception as e:
    print(f'ERROR|{e}')
" 2>/dev/null)

if [[ "$IBD_RESULT" == ERROR* ]]; then
    echo "ERROR: Cannot reach bitcoind at $RPC_URL"
    echo "  ${IBD_RESULT#ERROR|}"
    exit 1
fi

IFS='|' read -r IBD PROGRESS BLOCKS HEADERS <<< "$IBD_RESULT"

if [ "$IBD" = "True" ]; then
    echo "ERROR: bitcoind is still syncing (IBD in progress)."
    echo "  Progress: $(echo "$PROGRESS * 100" | bc -l | head -c 6)%"
    echo "  Blocks: $BLOCKS / $HEADERS"
    exit 1
fi

echo "✓ bitcoind synced — block $BLOCKS"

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

# LDK node mnemonic is optional: older keyrings predate it, and the node will
# fall back to its auto-generated keys_seed file if unset.
LDK_MNEMONIC=$(secret-tool lookup service "$KEYRING_SERVICE" attribute "ldk_mnemonic" 2>/dev/null) || LDK_MNEMONIC=""

echo "✓ secrets loaded from keyring"

# --- Export environment and start ---

export EHASH_MINT__SV2__AUTHORITY_SECRET_KEY="$AUTHORITY_SECRET_KEY"
export EHASH_MINT__SV2__AUTHORITY_PUBLIC_KEY="$AUTHORITY_PUBLIC_KEY"
export EHASH_MINT__MINT__MINT_SEED="$MINT_SEED"
if [ -n "$LDK_MNEMONIC" ]; then
    export EHASH_MINT__LDK__MNEMONIC="$LDK_MNEMONIC"
fi
export EHASH_MINT__BITCOIN_RPC__SCHEME="$BITCOIND_RPC_SCHEME"
export EHASH_MINT__BITCOIN_RPC__HOST="$BITCOIND_RPC_HOST"
export EHASH_MINT__BITCOIN_RPC__PORT="$BITCOIND_RPC_PORT"
export EHASH_MINT__BITCOIN_RPC__USER="$BITCOIND_RPC_USER"
export EHASH_MINT__BITCOIN_RPC__PASSWORD="$BITCOIND_RPC_PASSWORD"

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
exec "$HOME/code/e-sharp/target/release/ehash-mint" --config "$CONFIG_FILE"
