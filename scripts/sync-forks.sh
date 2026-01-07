#!/usr/bin/env bash
set -euo pipefail

# Sync all forks with their upstream repositories

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(dirname "$SCRIPT_DIR")"

echo "Syncing forks with upstream..."

# Stratum fork
echo ""
echo "=== Syncing stratum fork ==="
cd "$ROOT_DIR/forks/stratum"
git fetch origin
git fetch upstream 2>/dev/null || git remote add upstream https://github.com/stratum-mining/stratum.git && git fetch upstream
git checkout main
git merge upstream/main --no-edit || echo "No changes to merge or conflict detected"
git push origin main

# sv2-apps fork
echo ""
echo "=== Syncing sv2-apps fork ==="
cd "$ROOT_DIR/forks/sv2-apps"
git fetch origin
git fetch upstream 2>/dev/null || git remote add upstream https://github.com/stratum-mining/sv2-apps.git && git fetch upstream
git checkout main
git merge upstream/main --no-edit || echo "No changes to merge or conflict detected"
git push origin main

# CDK fork
echo ""
echo "=== Syncing cdk fork ==="
cd "$ROOT_DIR/forks/cdk"
git fetch origin
git fetch upstream 2>/dev/null || git remote add upstream https://github.com/cashubtc/cdk.git && git fetch upstream
git checkout main
git merge upstream/main --no-edit || echo "No changes to merge or conflict detected"
git push origin main

echo ""
echo "Fork sync complete!"
