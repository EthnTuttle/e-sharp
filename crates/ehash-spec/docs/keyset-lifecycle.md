# Keyset Lifecycle

Keysets in ehash rotate to enable payout. Each keyset accumulates ehash token
issuance while in the Active state, then transitions through a state machine
until tokens become redeemable for sats.

With difficulty tranches enabled, **N keysets** (one per tranche) are Active
simultaneously. All tranche keysets rotate together as a unit when a payout
trigger fires. A share is issued against the keyset corresponding to the
tranche that contains its difficulty ratio.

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
                             │ [melting_expiry_blocks exceeded]
                             v
                      ┌─────────────┐
                      │   EXPIRED   │
                      └─────────────┘
```

## State Definitions

### Active

The keyset is actively issuing ehash tokens to miners in exchange for valid
shares. With tranches, one keyset per tranche is Active simultaneously.

**Data**: None (unit variant).

**Valid operations**:
- Issue tokens (`record_issued`)
- Transition to Calculating (on payout trigger)

**Transition preconditions**: A `PayoutTrigger` must fire (BlockFound,
LnPayment, or DifficultyRetarget). All active tranche keysets rotate out
together and a new set of Active keysets is created.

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
- To Expired: `now - entered_at >= melting_expiry_blocks`

### Expired

The melting window has closed. Unredeemed tokens are forfeited and unredeemed
sats are returned to the operator.

**Data**:
- `expired_at: u64` -- unix timestamp
- `unredeemed_ehash: u64` -- tokens not redeemed
- `unredeemed_sats: u64` -- sats not claimed

**Valid operations**: None. Terminal state.

## Payout Triggers

Rotation is caused by one of three `PayoutTrigger` variants:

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

### DifficultyRetarget

```rust
DifficultyRetarget {
    height: u64,            // height at which retarget occurred
    new_difficulty: f64,    // new network difficulty
    prev_difficulty: f64,   // previous network difficulty
}
```

This trigger rotates active keysets but does **not** introduce new sats. The
outgoing keysets carry their issued ehash forward via bucketing with the next
block-found or LN-payment trigger that reaches Melting.

#### Why epoch separation matters

Issuance itself is difficulty-invariant: JDC recomputes `difficulty_ratio` against
the live network target for every share, and tranche bands are defined in ratio
space, so they rescale automatically at a retarget. A miner's share lands in the
same tranche before and after.

Redemption is not invariant. Every keyset in a payout round divides one sat pool by
weighted issued ehash, so a keyset spanning a retarget would pay pre- and
post-retarget shares at the same rate — even though a `difficulty_ratio` of 1.0
after a +5% retarget represents 5% more absolute work than the same ratio before
it. Separating the epochs is what keeps the split fair.

#### Detection

Two independent sources feed detection, and both are idempotent:

1. **`ChainTipUpdate.n_bits`** from JDC, taken from `SetNewPrevHash`.
2. **Bitcoin RPC polling** — `getblockchaininfo` + `getblockheader` every
   `retarget_poll_interval_secs`. This is the backstop that makes epoch separation
   work in pool mode, with no JDC connected, or against a JDC build predating the
   `n_bits` field.

A retarget is a change in nBits against the **persisted** last-observed epoch
(`ehash_chain_epoch`, one row). Persistence is what stops a mint restart from
re-detecting a phantom retarget. Three guards suppress spurious rotations:

| Condition | Behaviour |
|-----------|-----------|
| No stored epoch (first observation ever) | Record the epoch, do not rotate — there are no earlier-epoch shares to protect |
| nBits unchanged | Same epoch, no action |
| `height % 2016 != 0` and `retarget_require_epoch_boundary` | Not a retarget. Mainnet and signet only change difficulty on boundaries; testnet3's min-difficulty rule flaps nBits between ordinary blocks, and honouring that would rotate keysets every few minutes |

The new epoch is persisted **before** rotating. A crash in between therefore misses
one rotation rather than replaying it — strictly the safer failure.

#### Rotation

For each active keyset, in tranche order:

1. Skip it if `total_issued_ehash == 0`. An empty keyset has no shares to protect,
   and rotating it would strand a dead keyset in the bucket and burn a CDK rotation.
2. Transition Active → Calculating with the `DifficultyRetarget` trigger.
3. Add it to the orphan bucket for its tranche.
4. Rotate a fresh CDK keyset in as Active for that tranche.

A retarget keyset is thus simultaneously Calculating *and* bucketed, but it is paid
exactly once: `check_confirmations` matures only `BlockFound` triggers, so the
bucket is its only route to a payout, and `distribute_payout` dedups its claimant
list.

## Payout Calculation

When tranche keysets transition from Calculating to Melting, each tranche
receives an independent payout ratio computed via weighted pool allocation.
All tranche keysets from the same rotation round transition together.

```text
fee_sats        = source_amount * mint_fee_percent / 100
available_sats  = source_amount - fee_sats
weighted_total  = Σ(weight_i * issued_ehash_i)    // all tranches + bucketed orphans

For each tranche keyset i:
  pool_share_i       = (weight_i * issued_ehash_i) / weighted_total
  tranche_available  = floor(pool_share_i * available_sats)
  ehash_to_sat_ratio = tranche_available / issued_ehash_i
```

Where `source_amount` is either the coinbase value (block trigger) or the
LN payment amount. The fee is truncated (floor division) so sub-sat fees
round in favor of miners.

Higher-weight tranches receive a proportionally larger share of the sat pool
per ehash issued. This compensates miners who contributed harder shares
(higher difficulty ratio) even though supply compression means they received
fewer ehash tokens.

For a 2% fee on a 1,000,000 sat coinbase with two tranches:
- Tranche 1: weight=1, issued=800,000 ehash, weighted=800,000
- Tranche 2: weight=2, issued=400,000 ehash, weighted=800,000
- `weighted_total = 1,600,000`
- `available_sats = 980,000`
- Tranche 1 ratio: `floor(0.5 * 980,000) / 800,000 = 0.6125`
- Tranche 2 ratio: `floor(0.5 * 980,000) / 400,000 = 1.225`

If zero ehash was issued against a tranche keyset (edge case), its ratio is
0.0 and no redemption is possible. Its pool share is redistributed to other
tranches.

### Disjointness invariant

One payout event yields exactly one sat pool, and every claimant gets a
**disjoint** slice of it. `Σ available_sats` over all keysets written by a single
payout is at most the post-fee pool.

This is a fund-safety property, not bookkeeping. `try_record_redemption` gates a
melt on `(available_sats - paid_out_sats) >= amount` **per keyset row**, so if two
rows each carried the full pool as their `available_sats`, each could pay it out in
full and the mint would owe N× the sats it holds. Consequently:

- All claimants for one payout are distributed in a **single**
  `distribute_payout(&claimant_ids, payout_sats)` call — never once per keyset with
  the same amount.
- `distribute_payout` dedups its claimant list, so a keyset appearing in both the
  trigger cohort and the bucket receives one slice.
- Each row's `total_ehash` is its **own** issuance, matching its own slice, so
  `available_sats / total_ehash` equals the stored ratio and expiry reports correct
  unredeemed figures.

`bucketed_keysets` on a Melting row lists the other claimants for display in melt
quotes; it does not affect what backs the row.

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

Orphan bucketing is **per-tranche**: orphaned Tranche-2 tokens bucket with
the next rotation round's Tranche-2 keyset, preserving weight semantics.

When a keyset is orphaned:

1. Its state transitions to `Orphaned`.
2. Its `keyset_id` is added to the orphan bucket for its tranche index
   (persistent per-tranche set).
3. The bucket accumulates until the next block reaches 100 confirmations.
4. At that point, `transition_to_melting` combines, for each tranche `i`:
   - The confirming tranche-`i` keyset's `total_issued_ehash`
   - All orphan-bucket keysets for tranche `i`'s `total_issued_ehash`
5. Weighted ratios are computed across all tranches using the combined
   per-tranche totals (see Payout Calculation).
6. All keysets (confirming + orphaned, per tranche) transition to Melting
   with their respective tranche ratio, `available_sats`, and
   `bucketed_keysets` list.
7. The per-tranche orphan buckets are cleared.

### Chained Orphans

If a block that was expected to resolve the orphan bucket is itself orphaned,
the newly-orphaned keyset joins the bucket. The bucket continues to
accumulate until a block finally confirms. There is no limit on chain depth;
all orphaned keysets resolve together.

## Melting Window

The melting window is time-limited. Default duration is 1,209,600 seconds
(2 weeks), configured via `melting_expiry_blocks`.

During the window:
- `remaining_sats = available_sats - paid_out_sats`
- Each redemption checks `sat_amount <= remaining_sats`
- Each redemption checks `sat_amount >= min_melt_sats`
- `paid_out_sats` and `redeemed_ehash` are incremented atomically

The `expires_at` timestamp is `entered_at + melting_expiry_blocks`. After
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
| `melting_expiry_blocks` | `u64` | `1,209,600` | Melting window duration (2 weeks) |
| `ln_liquidity_threshold_sats` | `u64` | `1,000,000` | Minimum LN payment to trigger rotation (1M sats / 0.01 BTC) |
| `mint_fee_percent` | `f64` | `2.0` | Fee deducted before ratio calculation (2%) |
| `default_min_melt_sats` | `u64` | `1,000` | Minimum redemption amount per melt operation |
| `state_check_interval_secs` | `u64` | `60` | Background maintenance loop interval |
| `mock_coinbase_sats` | `Option<u64>` | `None` | Override coinbase value for dev/testing (bypasses RPC) |
| `retarget_detection_enabled` | `bool` | `true` | Rotate keysets forward on a difficulty retarget |
| `retarget_require_epoch_boundary` | `bool` | `true` | Only treat an nBits change as a retarget at `height % 2016 == 0`. Set `false` only on testnet3, where the min-difficulty rule flaps nBits between ordinary blocks |
| `retarget_poll_interval_secs` | `u64` | `600` | Chain-tip poll interval for the Bitcoin RPC retarget backstop. Ignored without `[bitcoin_rpc]` |

Helper methods on `KeysetLifecycleConfig`:
- `calculate_fee_sats(total_sats)` -- fee amount (truncated)
- `calculate_available_sats(total_sats)` -- after fee deduction
- `calculate_ratio(total_sats, total_ehash)` -- returns `(ratio, available_sats)`
- `calculate_weighted_ratios(total_sats, tranche_issuances, tranche_weights)` --
  the single-pool weighted split; returns `(ratio, available_sats)` per claimant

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

A separate task polls the chain tip every `retarget_poll_interval_secs` when
`[bitcoin_rpc]` is configured, feeding the result through the same
`record_chain_tip` path an Sv2 `ChainTipUpdate` takes. Bitcoin RPC is a blocking
client, so every call runs on `spawn_blocking` rather than stalling a runtime
worker for the RPC timeout.

## Persistence

Lifecycle state lives in SQLite alongside the mint database:

| Table | Contents |
|-------|----------|
| `ehash_keyset_lifecycle` | One row per keyset: state, tranche index, issuance, payout figures |
| `ehash_orphan_bucket` | Keysets awaiting the next payout, per tranche |
| `ehash_chain_tips` | `(height, prev_hash, n_bits)` — recent tips; pruned to the last 200 |
| `ehash_chain_epoch` | Single row (`id = 1`): last observed nBits, the height it was seen at, and a timestamp |

`ehash_chain_tips.n_bits` is nullable so "we never learned this tip's nBits" stays
distinguishable from a real value, and an upsert never overwrites a known nBits
with NULL.

### Height space

The recorded tip height is the mint's expiry clock, and it must stay in one space.
An earlier JDC reported a local counter (0, 1, 2, …) rather than the absolute BIP34
height; a mint carrying counter-space tips that suddenly accepted a real mainnet
height would see `blocks_elapsed` jump by ~900,000 and expire every Melting keyset
on the spot, permanently forfeiting user tokens.

`record_chain_tip` therefore rejects a forward jump larger than 2016 blocks, logging
loudly. Equal or lower heights (re-sends, reorgs, late messages) are always accepted.
To adopt a new height space, an operator clears `ehash_chain_tips` deliberately.
