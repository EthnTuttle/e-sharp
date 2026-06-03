# Keyset Lifecycle

Keysets in ehash rotate to enable payout. Each keyset accumulates ehash token
issuance while in the Active state, then transitions through a state machine
until tokens become redeemable for sats. Only one keyset is Active at any
given time; rotation occurs when a payout trigger fires (block found or
Lightning payment received).

## State Machine

```text
                             ┌─────────────────────────────────┐
                             │         [Block Found]           │
                             v                                 │
  ┌────────┐          ┌─────────────┐     [Reorg detected]   │
  │ ACTIVE │─────────>│ CALCULATING │──────────────────> ┌──────────┐
  └────────┘          └─────────────┘                    │ ORPHANED │
       │                     │                           └──────────┘
       │ [LN Payment]       │                                │  ^
       │                     │                                │  │
       │                     │ [100 confirmations             │  └── [chained
       │                     │  OR instant for LN]            │       orphan]
       │                     v                                │
       │              ┌─────────────┐ <───────────────────────┘
       └─────────────>│   MELTING   │   [bucketed with next confirmed block]
                      └─────────────┘
                             │
                             │ [melting_duration_secs exceeded]
                             v
                      ┌─────────────┐
                      │   EXPIRED   │
                      └─────────────┘
```

## State Definitions

### Active

The keyset is actively issuing ehash tokens to miners in exchange for valid
shares. Only one keyset may be Active at a time.

**Data**: None (unit variant).

**Valid operations**:
- Issue tokens (`record_issued`)
- Transition to Calculating (on payout trigger)

**Transition preconditions**: A `PayoutTrigger` must fire (BlockFound or
LnPayment). The current keyset rotates out and a new Active keyset is created.

### Calculating

The keyset is computing its payout ratio. For block-triggered keysets this
means waiting for coinbase maturity; for LN-triggered keysets the transition
to Melting is immediate since the liquidity amount is already known.

**Data**:
- `trigger: PayoutTrigger` -- what caused rotation
- `started_at: u64` -- unix timestamp
- `started_at_height: u64` -- block height when rotation occurred

**Valid operations**:
- Transition to Orphaned (reorg detection)
- Transition to Melting (maturity reached or instant for LN)

**Transition preconditions**:
- To Orphaned: block hash no longer in canonical chain (Bitcoin RPC verification)
- To Melting: `current_height - found_at_height >= coinbase_maturity_blocks` AND
  coinbase value successfully queried, OR trigger is LnPayment (instant)

### Orphaned

The block associated with this keyset was orphaned during a chain
reorganization. The keyset's issued ehash is preserved and will be bucketed
with the next block that reaches maturity.

**Data**:
- `orphaned_at: u64` -- unix timestamp of detection
- `original_block_hash: [u8; 32]` -- the orphaned block's hash

**Valid operations**:
- Transition to Melting (when the next confirmed block triggers melting and
  drains the orphan bucket)

**Transition preconditions**:
- Another keyset's block reaches 100 confirmations, triggering
  `transition_to_melting` which includes all orphan-bucket keysets.

### Melting

Tokens are redeemable. Users may melt ehash for sats at the fixed ratio
computed when this state was entered. A time-limited window constrains
redemption.

**Data**:
- `ehash_to_sat_ratio: f64` -- fixed sats per ehash
- `available_sats: u64` -- total sats in the pool (after fee)
- `total_ehash: u64` -- combined ehash (this keyset + bucketed orphans)
- `min_melt_sats: u64` -- minimum redemption amount
- `entered_at: u64` -- unix timestamp
- `bucketed_keysets: Vec<KeysetId>` -- orphaned keysets sharing this payout
- `paid_out_sats: u64` -- sats redeemed so far
- `redeemed_ehash: u64` -- ehash redeemed so far

**Valid operations**:
- Record redemption (`record_redemption`)
- Transition to Expired (timeout)

**Transition preconditions**:
- To Expired: `now - entered_at >= melting_duration_secs`

### Expired

The melting window has closed. Unredeemed tokens are forfeited and unredeemed
sats are returned to the operator.

**Data**:
- `expired_at: u64` -- unix timestamp
- `unredeemed_ehash: u64` -- tokens not redeemed
- `unredeemed_sats: u64` -- sats not claimed

**Valid operations**: None. Terminal state.

## Payout Triggers

Rotation is caused by one of two `PayoutTrigger` variants:

### BlockFound

Sent via `BlockFoundReport` from JDC in solo mining mode.

```rust
BlockFound {
    block_hash: [u8; 32],   // the mined block
    prev_hash: [u8; 32],    // chain tip when block was found
    found_at_height: u64,   // height counter from JDC
}
```

Requires 100 confirmations (tracked via `ChainTipUpdate` messages) before
the coinbase value can be queried and the ratio calculated.

### LnPayment

Received via inbound BOLT12 payment to the mint's LDK node.

```rust
LnPayment {
    payment_hash: [u8; 32], // LN payment hash
    amount_sats: u64,       // amount received
}
```

Transition to Melting is instant -- the liquidity amount is known at receipt.
Zero-amount payments are ignored. Any non-zero payment triggers rotation.

## Payout Calculation

When a keyset transitions from Calculating to Melting, the payout ratio is
computed and fixed for the lifetime of that Melting state.

```text
fee_sats       = source_amount * mint_fee_percent / 100
available_sats = source_amount - fee_sats
total_ehash    = keyset_ehash + sum(bucketed_orphan_ehash)
ehash_to_sat_ratio = available_sats / total_ehash
```

Where `source_amount` is either the coinbase value (block trigger) or the
LN payment amount. The fee is truncated (floor division) so sub-sat fees
round in favor of miners.

For a 2% fee on a 1,000,000 sat coinbase with 1,000,000 ehash issued:
- `fee_sats = 20,000`
- `available_sats = 980,000`
- `ehash_to_sat_ratio = 0.98`

If zero ehash was issued against the keyset (edge case), the ratio is 0.0
and no redemption is possible.

## Orphan Handling

### Detection

Orphan detection uses two signals:

1. **ChainTipUpdate mismatch** (fast path): Each `ChainTipUpdate` carries the
   new `prev_hash`. If a keyset in Calculating state has a `block_hash` that
   does not appear as an ancestor of the new tip, it is a reorg candidate.

2. **Bitcoin RPC verification** (confirmation): `is_block_in_chain(block_hash)`
   queries the node. If the block is not in the canonical chain (not found or
   negative confirmations), the orphan is confirmed.

If Bitcoin RPC is unavailable the check is skipped and retried on the next
maintenance cycle. Orphan detection is best-effort; false negatives delay
detection but do not cause loss.

### Bucketing

When a keyset is orphaned:

1. Its state transitions to `Orphaned`.
2. Its `keyset_id` is added to the orphan bucket (persistent set).
3. The bucket accumulates until the next block reaches 100 confirmations.
4. At that point, `transition_to_melting` combines:
   - The confirming keyset's `total_issued_ehash`
   - All orphan-bucket keysets' `total_issued_ehash`
5. A single `ehash_to_sat_ratio` is computed over the combined total.
6. All keysets (confirming + orphaned) transition to Melting with the same
   ratio, `available_sats`, and `bucketed_keysets` list.
7. The orphan bucket is cleared.

### Chained Orphans

If a block that was expected to resolve the orphan bucket is itself orphaned,
the newly-orphaned keyset joins the bucket. The bucket continues to
accumulate until a block finally confirms. There is no limit on chain depth;
all orphaned keysets resolve together.

## Melting Window

The melting window is time-limited. Default duration is 1,209,600 seconds
(2 weeks), configured via `melting_duration_secs`.

During the window:
- `remaining_sats = available_sats - paid_out_sats`
- Each redemption checks `sat_amount <= remaining_sats`
- Each redemption checks `sat_amount >= min_melt_sats`
- `paid_out_sats` and `redeemed_ehash` are incremented atomically

The `expires_at` timestamp is `entered_at + melting_duration_secs`. After
expiry the keyset transitions to Expired and no further redemptions are
accepted.

## Expiry

When a keyset expires:
- `unredeemed_ehash = total_ehash - redeemed_ehash`
- `unredeemed_sats = available_sats - paid_out_sats`
- Unredeemed tokens are permanently forfeited (no recovery)
- Unredeemed sats are returned to the mint operator

Expiry is checked by the periodic maintenance task and by explicit calls to
`check_expiry()`.

## Configuration

All fields of `KeysetLifecycleConfig` with types and defaults:

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `coinbase_maturity_blocks` | `u64` | `100` | Confirmations required before coinbase is spendable (Bitcoin consensus rule) |
| `melting_duration_secs` | `u64` | `1,209,600` | Melting window duration (2 weeks) |
| `ln_liquidity_threshold_sats` | `u64` | `1,000,000` | Minimum LN payment to trigger rotation (1M sats / 0.01 BTC) |
| `mint_fee_percent` | `f64` | `2.0` | Fee deducted before ratio calculation (2%) |
| `default_min_melt_sats` | `u64` | `1,000` | Minimum redemption amount per melt operation |
| `state_check_interval_secs` | `u64` | `60` | Background maintenance loop interval |
| `mock_coinbase_sats` | `Option<u64>` | `None` | Override coinbase value for dev/testing (bypasses RPC) |

Helper methods on `KeysetLifecycleConfig`:
- `calculate_fee_sats(total_sats)` -- fee amount (truncated)
- `calculate_available_sats(total_sats)` -- after fee deduction
- `calculate_ratio(total_sats, total_ehash)` -- returns `(ratio, available_sats)`

## Maintenance

The `KeysetLifecycleManager::run_maintenance()` method performs periodic
housekeeping. It should be called from a background task at
`state_check_interval_secs` intervals.

Each maintenance cycle:

1. **Expiry check**: Scan Melting keysets for exceeded duration, transition
   to Expired.
2. **Orphan detection**: Re-check Calculating keysets against Bitcoin RPC
   (if configured) for reorgs that may have been missed.
3. **Confirmation check**: Re-evaluate Calculating keysets against the latest
   stored chain tip height to trigger maturity transitions.
4. **Chain tip pruning**: Remove chain tip entries older than 200 blocks to
   bound storage growth.

The maintenance report returns counts of expired keysets and pruned chain
tips for observability.
