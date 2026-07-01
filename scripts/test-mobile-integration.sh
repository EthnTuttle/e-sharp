#!/usr/bin/env bash
# Integration verification for ehash mobile companion components.
#
# Verifies:
#   1. ehash-mobile-core Rust crate compiles and tests pass
#   2. Translator compiles with iroh-transport (RPC handlers)
#   3. generate_hpub() produces valid bech32m output (via cargo test)
#   4. workspace check passes (no regressions)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$SCRIPT_DIR"

PASS=0
FAIL=0

pass() { echo "  ✓ $1"; PASS=$((PASS + 1)); }
fail() { echo "  ✗ $1"; FAIL=$((FAIL + 1)); }

echo "=== ehash Mobile Integration Verification ==="
echo ""

# 1. ehash-mobile-core: cargo check
echo "[1/4] Checking ehash-mobile-core compilation..."
if cargo check -p ehash-mobile-core 2>/dev/null; then
    pass "ehash-mobile-core compiles"
else
    fail "ehash-mobile-core compilation failed"
fi

# 2. ehash-mobile-core: cargo test
echo "[2/4] Running ehash-mobile-core tests..."
TEST_OUTPUT=$(cargo test -p ehash-mobile-core 2>&1)
if echo "$TEST_OUTPUT" | grep -q "0 failed"; then
    pass "ehash-mobile-core tests pass"
else
    fail "ehash-mobile-core tests failed"
    echo "$TEST_OUTPUT" | tail -5
fi

# 3. Translator: cargo check with iroh-transport
echo "[3/4] Checking Translator RPC compilation..."
if (cd forks/sv2-apps/miner-apps && cargo check -p translator_sv2 --features iroh-transport 2>/dev/null); then
    pass "Translator compiles with iroh-transport (RPC handlers present)"
else
    fail "Translator compilation with iroh-transport failed"
fi

# 4. Workspace check (no regressions)
echo "[4/4] Full workspace check..."
if cargo check --workspace 2>/dev/null; then
    pass "Workspace compiles cleanly"
else
    fail "Workspace check failed"
fi

echo ""
echo "=== Results: $PASS passed, $FAIL failed ==="
if [ "$FAIL" -gt 0 ]; then
    exit 1
fi
