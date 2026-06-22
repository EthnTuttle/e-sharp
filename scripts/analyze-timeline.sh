#!/usr/bin/env bash
set -euo pipefail

LOG_DIR="${1:-$(cd "$(dirname "$0")/.." && pwd)/logs}"
LOG_FILE="$LOG_DIR/ehash-mint.log"

if [ ! -f "$LOG_FILE" ]; then
    echo "Error: $LOG_FILE not found. Run ./scripts/export-logs.sh first."
    exit 1
fi

echo "=== Timeline Analysis ==="
echo "Source: $LOG_FILE"
echo ""

FIRST_TS=$(head -1 "$LOG_FILE" | grep -oP '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}')
LAST_TS=$(tail -1 "$LOG_FILE" | grep -oP '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}')
echo "Run period: $FIRST_TS → $LAST_TS"
echo ""

echo "--- Shares per hour ---"
echo ""

grep 'ehash.report.received' "$LOG_FILE" \
    | grep -oP '^\d{4}-\d{2}-\d{2}T\d{2}' \
    | uniq -c \
    | awk '
BEGIN {
    printf "%-16s | %6s | %s\n", "Hour", "Shares", "Rate"
    printf "%-16s-+-%6s-+-%s\n", "----------------", "------", "----------------------------------------"
    total = 0; hours = 0; max_h = 0; min_h = 999999
}
{
    count = $1; hour = $2
    total += count; hours++
    if (count > max_h) max_h = count
    if (count < min_h) min_h = count
    bar_len = int(count / 10)
    bar = ""
    for (i = 0; i < bar_len; i++) bar = bar "#"
    printf "%-16s | %6d | %s\n", hour, count, bar
}
END {
    printf "\n"
    printf "  Total hours: %d\n", hours
    printf "  Total shares: %d\n", total
    printf "  Avg/hour: %.0f\n", total/hours
    printf "  Min/hour: %d\n", min_h
    printf "  Max/hour: %d\n", max_h
}'

echo ""
echo "--- Errors per hour (tranche miss) ---"
echo ""

ERRORS=$(grep 'does not fall within any configured tranche' "$LOG_FILE" | grep -oP '^\d{4}-\d{2}-\d{2}T\d{2}' | uniq -c)

if [ -z "$ERRORS" ]; then
    echo "  No tranche-miss errors found."
else
    echo "$ERRORS" | awk '
    BEGIN {
        printf "%-16s | %6s\n", "Hour", "Errors"
        printf "%-16s-+-%6s\n", "----------------", "------"
        total = 0
    }
    {
        printf "%-16s | %6d\n", $2, $1
        total += $1
    }
    END {
        printf "\n  Total tranche-miss errors: %d\n", total
    }'
fi

echo ""
echo "--- Estimated issuance per hour (current config) ---"
echo ""

grep 'ehash.report.received' "$LOG_FILE" \
    | sed 's/.*ehash_json: //' \
    | jq -r '
        (.ts / 3600 | floor) as $hour |
        .difficulty_ratio as $r |
        if $r <= 0 then 1
        elif $r < 1.0 then (($r * 1000000) | round | if . < 1 then 1 else . end)
        else 0
        end |
        "\($hour) \(.)"
    ' \
    | awk '
    {
        hour = $1; amount = $2
        hours[hour] += amount
        counts[hour]++
    }
    END {
        n = asorti(hours, sorted)
        printf "%-12s | %8s | %6s | %8s\n", "Hour (unix)", "Ehash", "Shares", "Avg/share"
        printf "%-12s-+-%8s-+-%6s-+-%8s\n", "------------", "--------", "------", "--------"
        total_ehash = 0
        for (i = 1; i <= n; i++) {
            h = sorted[i]
            avg = (counts[h] > 0) ? hours[h] / counts[h] : 0
            printf "%-12s | %8d | %6d | %8.1f\n", h, hours[h], counts[h], avg
            total_ehash += hours[h]
        }
        printf "\n  Total ehash this run: %d\n", total_ehash
        printf "  Avg ehash/hour: %.0f\n", total_ehash / n
    }'

echo ""
echo "--- Gap detection ---"
echo ""

grep 'ehash.report.received' "$LOG_FILE" \
    | sed 's/.*ehash_json: //' \
    | jq -r '.ts' \
    | sort -n \
    | awk '
    BEGIN { prev = 0; gaps = 0 }
    {
        if (prev > 0) {
            delta = $1 - prev
            if (delta > 300) {
                mins = delta / 60
                printf "  Gap: %d min (from ts %d to %d)\n", mins, prev, $1
                gaps++
            }
        }
        prev = $1
    }
    END {
        if (gaps == 0) printf "  No gaps > 5 minutes detected.\n"
        else printf "\n  Total gaps > 5 min: %d\n", gaps
    }'
