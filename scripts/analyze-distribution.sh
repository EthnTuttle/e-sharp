#!/usr/bin/env bash
set -euo pipefail

LOG_DIR="${1:-$(cd "$(dirname "$0")/.." && pwd)/logs}"
LOG_FILE="$LOG_DIR/ehash-mint.log"

if [ ! -f "$LOG_FILE" ]; then
    echo "Error: $LOG_FILE not found. Run ./scripts/export-logs.sh first."
    exit 1
fi

echo "=== Difficulty Ratio Distribution ==="
echo "Source: $LOG_FILE"
echo ""

RATIOS=$(grep 'ehash.report.received' "$LOG_FILE" | sed 's/.*ehash_json: //' | jq -r '.difficulty_ratio')
TOTAL=$(echo "$RATIOS" | wc -l)

echo "Total shares: $TOTAL"
echo ""

echo "$RATIOS" | awk -v total="$TOTAL" '
BEGIN {
    buckets[0] = "= 0.0"
    buckets[1] = "(0.0, 0.5)"
    buckets[2] = "[0.5, 1.0)"
    buckets[3] = "[1.0, 2.0)"
    buckets[4] = "[2.0, 5.0)"
    buckets[5] = "[5.0, 10.0)"
    buckets[6] = "[10.0, 50.0)"
    buckets[7] = "[50.0, inf)"
    for (i = 0; i < 8; i++) counts[i] = 0
    nonzero_count = 0
    sum = 0
    max_val = 0
}
{
    v = $1 + 0
    if (v == 0)         counts[0]++
    else if (v < 0.5)   counts[1]++
    else if (v < 1.0)   counts[2]++
    else if (v < 2.0)   counts[3]++
    else if (v < 5.0)   counts[4]++
    else if (v < 10.0)  counts[5]++
    else if (v < 50.0)  counts[6]++
    else                 counts[7]++

    if (v > 0) {
        nonzero_count++
        sum += v
        nonzero_vals[nonzero_count] = v
        if (v > max_val) max_val = v
    }
}
END {
    printf "%-14s | %6s | %6s | %s\n", "Range", "Count", "Pct", "Distribution"
    printf "%-14s-+-%6s-+-%6s-+-%s\n", "--------------", "------", "------", "----------------------------------------"

    for (i = 0; i < 8; i++) {
        pct = (counts[i] / total) * 100
        bar_len = int(pct / 2.5)
        bar = ""
        for (j = 0; j < bar_len; j++) bar = bar "#"

        marker = ""
        if (i >= 3) marker = " <-- ABOVE CEILING"

        printf "%-14s | %6d | %5.1f%% | %s%s\n", buckets[i], counts[i], pct, bar, marker
    }

    printf "\n"
    printf "--- Stats (non-zero ratios only, n=%d) ---\n", nonzero_count
    if (nonzero_count > 0) {
        printf "  Mean:   %.4f\n", sum / nonzero_count
        printf "  Max:    %.4f\n", max_val

        # Sort for percentiles
        n = nonzero_count
        for (i = 1; i <= n; i++) sorted[i] = nonzero_vals[i]
        for (i = 1; i <= n; i++) {
            for (j = i+1; j <= n; j++) {
                if (sorted[j] < sorted[i]) {
                    tmp = sorted[i]; sorted[i] = sorted[j]; sorted[j] = tmp
                }
            }
        }
        median_idx = int(n / 2) + 1
        p95_idx = int(n * 0.95) + 1
        p99_idx = int(n * 0.99) + 1
        if (p95_idx > n) p95_idx = n
        if (p99_idx > n) p99_idx = n

        printf "  Median: %.4f\n", sorted[median_idx]
        printf "  P95:    %.4f\n", sorted[p95_idx]
        printf "  P99:    %.4f\n", sorted[p99_idx]
    }

    above_ceiling = 0
    for (i = 3; i < 8; i++) above_ceiling += counts[i]
    printf "\n"
    printf "Current config ceiling = 1.0\n"
    printf "Shares above ceiling (tranche miss): %d (%.1f%%)\n", above_ceiling, (above_ceiling/total)*100
    printf "These shares get ZERO issuance — they are your hardest/best work.\n"
}'
