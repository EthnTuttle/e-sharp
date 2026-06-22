#!/usr/bin/env bash
set -euo pipefail

LOG_DIR="${1:-$(cd "$(dirname "$0")/.." && pwd)/logs}"
LOG_FILE="$LOG_DIR/ehash-mint.log"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

if [ ! -f "$LOG_FILE" ]; then
    echo "Error: $LOG_FILE not found. Run ./scripts/export-logs.sh first."
    exit 1
fi

echo "=== ehash-mint Log Summary ==="
echo "Source: $LOG_FILE"
echo ""

FIRST_LINE=$(head -1 "$LOG_FILE")
LAST_LINE=$(tail -1 "$LOG_FILE")
FIRST_TS=$(echo "$FIRST_LINE" | grep -oP '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}')
LAST_TS=$(echo "$LAST_LINE" | grep -oP '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}')

TOTAL_LINES=$(wc -l < "$LOG_FILE")
SHARE_COUNT=$(grep -c 'ehash.report.received' "$LOG_FILE" || true)
PROCESSED_COUNT=$(grep -c 'ehash.report.processed' "$LOG_FILE" || true)
TRANCHE_MISS=$(grep -c 'does not fall within any configured tranche' "$LOG_FILE" || true)
OTHER_ERRORS=$(grep 'ERROR' "$LOG_FILE" | grep -cv 'MissingPaths\|does not fall within' || true)
UNIQUE_PUBKEYS=$(grep 'ehash.report.received' "$LOG_FILE" | sed 's/.*ehash_json: //' | jq -r '.pubkey' | sort -u | wc -l)

echo "  Period:          $FIRST_TS → $LAST_TS"
echo "  Total log lines: $TOTAL_LINES"
echo ""
echo "  Shares received:    $SHARE_COUNT"
echo "  Shares processed:   $PROCESSED_COUNT"
echo "  Tranche-miss errors: $TRANCHE_MISS ($(echo "scale=1; $TRANCHE_MISS * 100 / $SHARE_COUNT" | bc)% of shares)"
echo "  Other errors:       $OTHER_ERRORS"
echo "  Unique pubkeys:     $UNIQUE_PUBKEYS"
echo ""

# Compute hours for rate
FIRST_EPOCH=$(date -d "$FIRST_TS" +%s 2>/dev/null || echo 0)
LAST_EPOCH=$(date -d "$LAST_TS" +%s 2>/dev/null || echo 0)
if [ "$FIRST_EPOCH" -gt 0 ] && [ "$LAST_EPOCH" -gt 0 ]; then
    DURATION_H=$(echo "scale=1; ($LAST_EPOCH - $FIRST_EPOCH) / 3600" | bc)
    RATE=$(echo "scale=0; $SHARE_COUNT / $DURATION_H" | bc 2>/dev/null || echo "?")
    echo "  Duration:        ${DURATION_H}h"
    echo "  Share rate:      ~${RATE}/hour"
    echo ""
fi

# Latest QuoteManagerStats
STATS_LINE=$(grep 'Quote manager stats' "$LOG_FILE" | tail -1 | grep -oP 'QuoteManagerStats\(.*\)')
if [ -n "$STATS_LINE" ]; then
    echo "  Latest stats: $STATS_LINE"
    echo ""
fi

echo "--- Health ---"
if [ "$TRANCHE_MISS" -gt 0 ]; then
    echo "  WARNING: $TRANCHE_MISS shares ($(echo "scale=1; $TRANCHE_MISS * 100 / $SHARE_COUNT" | bc)%) hit ceiling=1.0"
    echo "  These are your HARDEST shares getting zero issuance."
    echo "  Fix: extend ceiling or add higher tranches."
fi
if [ "$OTHER_ERRORS" -gt 0 ]; then
    echo "  NOTE: $OTHER_ERRORS non-tranche errors (check with grep ERROR | grep -v MissingPaths)"
fi
if [ "$TRANCHE_MISS" -eq 0 ] && [ "$OTHER_ERRORS" -eq 0 ]; then
    echo "  All clear."
fi

echo ""
echo "--- Detailed reports ---"
echo "  $SCRIPT_DIR/analyze-distribution.sh $LOG_DIR"
echo "  $SCRIPT_DIR/analyze-issuance.sh $LOG_DIR"
echo "  $SCRIPT_DIR/analyze-timeline.sh $LOG_DIR"
