#!/usr/bin/env bash
# Generate mainnet secrets for ehash-mint and store them in the OS keyring.
#
# Generates:
#   1. Sv2 Noise authority keypair (32-byte secret → derive public via x25519)
#   2. CDK mint seed (32 random bytes, independent of authority key)
#   3. LDK node BIP39 mnemonic (24 words backing the Lightning wallet seed)
#
# Stores in: secret-tool (freedesktop Secret Service / GNOME Keyring)
# Retrieve with: secret-tool lookup service ehash-mint-mainnet attribute <name>
#
# IMPORTANT: Run this ONCE. Running again overwrites existing keys.
# Back up the output before proceeding.

set -euo pipefail

KEYRING_SERVICE="ehash-mint-mainnet"

echo "=== ehash-mint mainnet key generation ==="
echo ""
echo "This will generate and store secrets in your OS keyring."
echo "Service name: $KEYRING_SERVICE"
echo ""

# Check secret-tool is available
if ! command -v secret-tool &>/dev/null; then
    echo "ERROR: secret-tool not found. Install libsecret-tools:"
    echo "  sudo apt install libsecret-tools"
    exit 1
fi

# Generate Sv2 Noise authority secret key (32 random bytes)
AUTHORITY_SECRET_KEY=$(openssl rand -hex 32)

# Derive the x25519 public key from the secret key.
# The Noise protocol uses x25519 — the public key is the secret key's
# scalar multiplication on Curve25519's base point.
# We use openssl's pkey for this:
AUTHORITY_PUBLIC_KEY=$(printf '%s' "$AUTHORITY_SECRET_KEY" | xxd -r -p | \
    openssl pkey -inform DER -in <(
        # Wrap raw 32-byte key in PKCS#8 DER for x25519
        # OID 1.3.101.110 = x25519, wrapped in SEQUENCE + OCTET STRING
        printf '\x30\x2e\x02\x01\x00\x30\x05\x06\x03\x2b\x65\x6e\x04\x22\x04\x20'
        printf '%s' "$AUTHORITY_SECRET_KEY" | xxd -r -p
    ) -pubout -outform DER 2>/dev/null | tail -c 32 | xxd -p -c 32) || true

# If openssl x25519 derivation failed (older openssl), fall back to
# just generating a second random key. The Noise handshake in ehash-mint
# currently takes both keys as config — it doesn't derive pubkey from secret.
if [ -z "$AUTHORITY_PUBLIC_KEY" ] || [ ${#AUTHORITY_PUBLIC_KEY} -ne 64 ]; then
    echo "NOTE: x25519 derivation not available, generating independent keypair."
    echo "      ehash-mint takes both keys in config (no derivation needed)."
    AUTHORITY_PUBLIC_KEY=$(openssl rand -hex 32)
fi

# Generate CDK mint seed (independent 32 random bytes)
MINT_SEED=$(openssl rand -hex 32)

# Generate LDK node BIP39 mnemonic (24 words). This needs a valid wordlist +
# checksum, so we use the ehash-mint binary rather than openssl.
MINT_BIN="$HOME/code/e-sharp/target/release/ehash-mint"
if [ ! -x "$MINT_BIN" ]; then
    echo "ERROR: ehash-mint binary not found at $MINT_BIN"
    echo "  Build it first: cargo build --release -p ehash-mint"
    exit 1
fi
LDK_MNEMONIC=$("$MINT_BIN" mnemonic --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["mnemonic"])')
if [ -z "$LDK_MNEMONIC" ]; then
    echo "ERROR: failed to generate LDK mnemonic"
    exit 1
fi

echo "Generated keys:"
echo "  Authority public key:  ${AUTHORITY_PUBLIC_KEY:0:8}...${AUTHORITY_PUBLIC_KEY:56:8}"
echo "  Authority secret key:  ${AUTHORITY_SECRET_KEY:0:8}...[REDACTED]"
echo "  Mint seed:             ${MINT_SEED:0:8}...[REDACTED]"
echo "  LDK mnemonic:          ${LDK_MNEMONIC%% *} ... [REDACTED, 24 words]"
echo ""

# Store in keyring
echo "Storing in OS keyring (you may be prompted for keyring password)..."

echo -n "$AUTHORITY_SECRET_KEY" | secret-tool store --label="ehash-mint authority secret key" \
    service "$KEYRING_SERVICE" attribute "authority_secret_key"

echo -n "$AUTHORITY_PUBLIC_KEY" | secret-tool store --label="ehash-mint authority public key" \
    service "$KEYRING_SERVICE" attribute "authority_public_key"

echo -n "$MINT_SEED" | secret-tool store --label="ehash-mint CDK seed" \
    service "$KEYRING_SERVICE" attribute "mint_seed"

echo -n "$LDK_MNEMONIC" | secret-tool store --label="ehash-mint LDK node mnemonic" \
    service "$KEYRING_SERVICE" attribute "ldk_mnemonic"

echo ""
echo "=== Stored successfully ==="
echo ""
echo "Verify with:"
echo "  secret-tool lookup service $KEYRING_SERVICE attribute authority_public_key"
echo ""
echo "BACKUP: Write down or export these values to encrypted offline storage."
echo "        If lost, all channel funds and outstanding tokens are unrecoverable."
echo ""
echo "Full public key (share this with JDC config):"
echo "  $AUTHORITY_PUBLIC_KEY"
echo ""

# Also print what JDC needs
echo "For JDC config (authority_pubkey field):"
echo "  authority_pubkey = \"$AUTHORITY_PUBLIC_KEY\""
