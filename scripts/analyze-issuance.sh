#!/usr/bin/env bash
set -euo pipefail

LOG_DIR="${1:-$(cd "$(dirname "$0")/.." && pwd)/logs}"
LOG_FILE="$LOG_DIR/ehash-mint.log"

if [ ! -f "$LOG_FILE" ]; then
    echo "Error: $LOG_FILE not found. Run ./scripts/export-logs.sh first."
    exit 1
fi

echo "=== Issuance Audit ==="
echo "Source: $LOG_FILE"
echo ""

SHARES=$(grep 'ehash.report.received' "$LOG_FILE" | sed 's/.*ehash_json: //')

echo "--- Current Config: single tranche [0.0, 1.0) base_reward=1,000,000 ---"
echo ""

echo "$SHARES" | jq -s '
def current_amount:
    .difficulty_ratio as $r |
    .block_found as $block |
    if $r <= 0 then 1
    elif $r < 1.0 then
        (($r * 1000000) | round | if . < 1 then 1 else . end) |
        if $block then . * 100 else . end
    else 0
    end;

map({ratio: .difficulty_ratio, block: .block_found, amount: current_amount}) |
{
    total_shares: length,
    got_minimum_1: (map(select(.amount == 1)) | length),
    got_more_than_1: (map(select(.amount > 1)) | length),
    got_zero_tranche_miss: (map(select(.amount == 0)) | length),
    total_ehash_issued: (map(.amount) | add),
    max_single_issuance: (map(.amount) | max),
    block_found_shares: (map(select(.block)) | length)
} |
"  Total shares:           \(.total_shares)",
"  Got minimum (1 ehash):  \(.got_minimum_1) (\(.got_minimum_1 * 100 / .total_shares | round)%)",
"  Got > 1 ehash:          \(.got_more_than_1) (\(.got_more_than_1 * 100 / .total_shares | round)%)",
"  Got ZERO (tranche miss):\(.got_zero_tranche_miss) (\(.got_zero_tranche_miss * 100 / .total_shares | round)%)",
"  Total ehash issued:     \(.total_ehash_issued)",
"  Max single issuance:    \(.max_single_issuance)",
"  Block-found shares:     \(.block_found_shares)",
"",
"  Problem: \(.got_zero_tranche_miss) of your hardest shares earn nothing."
' -r

echo ""
echo ""
echo "--- Proposed Config: 4 tranches covering [0.0, 50.0) ---"
echo ""
echo "  Tranche 0: [0.0,  1.0)  base_reward=100    weight=1"
echo "  Tranche 1: [1.0,  5.0)  base_reward=500    weight=5"
echo "  Tranche 2: [5.0, 15.0)  base_reward=1000   weight=15"
echo "  Tranche 3: [15.0, 50.0) base_reward=2000   weight=50"
echo ""

echo "$SHARES" | jq -s '
def proposed_amount:
    .difficulty_ratio as $r |
    .block_found as $block |
    if $r <= 0 then {amount: 1, tranche: 0}
    elif $r < 1.0 then
        {amount: ((($r - 0.0) * 100) | round | if . < 1 then 1 else . end), tranche: 0}
    elif $r < 5.0 then
        {amount: ((($r - 1.0) * 500) | round | if . < 1 then 1 else . end), tranche: 1}
    elif $r < 15.0 then
        {amount: ((($r - 5.0) * 1000) | round | if . < 1 then 1 else . end), tranche: 2}
    elif $r < 50.0 then
        {amount: ((($r - 15.0) * 2000) | round | if . < 1 then 1 else . end), tranche: 3}
    else
        {amount: 0, tranche: -1}
    end |
    if $block and .amount > 0 then .amount *= 100 else . end;

map({ratio: .difficulty_ratio, block: .block_found} + proposed_amount) |
{
    total_shares: length,
    tranche_miss: (map(select(.tranche == -1)) | length),
    total_ehash: (map(.amount) | add),
    per_tranche: (group_by(.tranche) | map({
        tranche: .[0].tranche,
        count: length,
        total_ehash: (map(.amount) | add),
        min_amount: (map(.amount) | min),
        max_amount: (map(.amount) | max),
        avg_amount: ((map(.amount) | add) / length | round)
    }))
} |
"  Total shares:       \(.total_shares)",
"  Tranche misses:     \(.tranche_miss) (ratio >= 50.0)",
"  Total ehash issued: \(.total_ehash)",
"",
"  Per-tranche breakdown:",
(.per_tranche[] |
    if .tranche == -1 then
        "    MISS (>=50):  count=\(.count) total=\(.total_ehash)"
    else
        "    Tranche \(.tranche):   count=\(.count) total=\(.total_ehash) avg=\(.avg_amount) min=\(.min_amount) max=\(.max_amount)"
    end)
' -r

echo ""
echo ""
echo "--- Comparison ---"
echo ""

echo "$SHARES" | jq -s '
def current_amount:
    .difficulty_ratio as $r |
    if $r <= 0 then 1
    elif $r < 1.0 then (($r * 1000000) | round | if . < 1 then 1 else . end)
    else 0
    end;

def proposed_amount:
    .difficulty_ratio as $r |
    if $r <= 0 then 1
    elif $r < 1.0 then ((($r - 0.0) * 100) | round | if . < 1 then 1 else . end)
    elif $r < 5.0 then ((($r - 1.0) * 500) | round | if . < 1 then 1 else . end)
    elif $r < 15.0 then ((($r - 5.0) * 1000) | round | if . < 1 then 1 else . end)
    elif $r < 50.0 then ((($r - 15.0) * 2000) | round | if . < 1 then 1 else . end)
    else 0
    end;

map({current: current_amount, proposed: proposed_amount}) |
{
    current_total: (map(.current) | add),
    proposed_total: (map(.proposed) | add),
    current_zeros: (map(select(.current == 0)) | length),
    proposed_zeros: (map(select(.proposed == 0)) | length),
    shares_improved: (map(select(.proposed > .current)) | length)
} |
"  Current config total ehash:  \(.current_total)",
"  Proposed config total ehash: \(.proposed_total)",
"  Current tranche misses:      \(.current_zeros)",
"  Proposed tranche misses:     \(.proposed_zeros)",
"  Shares that would improve:   \(.shares_improved)"
' -r
