#!/usr/bin/env bash
set -euo pipefail

LOGS_DIR="$(cd "$(dirname "$0")/.." && pwd)/logs"
mkdir -p "$LOGS_DIR"

SERVICES=(ehash-mint ehash-jdc ehash-translator)

# Default: since the current ehash-mint run started
if [ -n "${1:-}" ]; then
    SINCE="$1"
else
    START=$(systemctl --user show ehash-mint --property=ActiveEnterTimestamp | cut -d= -f2)
    if [ -n "$START" ] && [ "$START" != "" ]; then
        SINCE="$START"
    else
        SINCE="today"
    fi
fi
FORMAT="${2:-short-iso}"

for svc in "${SERVICES[@]}"; do
    out="$LOGS_DIR/${svc}.log"
    echo "Exporting $svc (since $SINCE) → $out"
    journalctl --user -u "$svc" --since "$SINCE" --output "$FORMAT" --no-pager > "$out" 2>/dev/null || true
done

# Combined interleaved log for cross-service analysis
combined="$LOGS_DIR/combined.log"
echo "Exporting combined log → $combined"
journalctl --user -u ehash-mint -u ehash-jdc -u ehash-translator \
    --since "$SINCE" --output "$FORMAT" --no-pager > "$combined" 2>/dev/null || true

# JSON export for programmatic analysis
for svc in "${SERVICES[@]}"; do
    out="$LOGS_DIR/${svc}.json"
    journalctl --user -u "$svc" --since "$SINCE" --output json --no-pager > "$out" 2>/dev/null || true
done

journalctl --user -u ehash-mint -u ehash-jdc -u ehash-translator \
    --since "$SINCE" --output json --no-pager > "$LOGS_DIR/combined.json" 2>/dev/null || true

echo "Done. Logs in $LOGS_DIR/"
ls -lh "$LOGS_DIR"
