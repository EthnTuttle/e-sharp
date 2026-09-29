# Keyset Lifecycle

Keysets in ehash rotate to enable payout. Each keyset signs ehash tokens while in
the Active state, then transitions through a state machine until its tokens
become redeemable for sats.

## Units and the Cohort

Every difficulty tranche `i` has its own Cashu unit, `ehash-t{i}`, and each unit
has **exactly one** active keyset. The active keysets of all tranche units form
the **cohort**. They rotate together when a payout trigger fires: each unit's
keyset moves out of Active, and CDK rotates that unit onto a fresh keyset that
becomes its new Active keyset.

A share is quoted in the unit of the tranche that contains its difficulty ratio,
and CDK signs a quote's outputs only on the active keyset of the quote's unit.
The lifecycle row of every keyset records its `unit` and `tranche_index`.

All rotations (block found, LN payment, retarget, startup reconciliation) and
every payout distribution run under a single `rotation_lock`. The cohort is read,
transitioned and rotated while the lock is held, so no quote is credited or
supply read between a keyset's snapshot and its transition.

The legacy `ehash` unit from mints that predate tranche units is never part of
the cohort. It is migrated once and then tombstoned (see
[Legacy Unit Migration](#legacy-unit-migration)).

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

Difficulty retargets and the legacy unit migration also move keysets from Active
to Calculating, with no sats of their own. Those keysets are bucket-forwarded:
they wait in the orphan bucket and are paid by the next payout.

## State Definitions

### Active

The keyset of its unit that CDK signs new tokens on. One keyset per tranche
unit is Active at a time.

**Data**: None (unit variant).

**Valid operations**:
- Credit share-time issuance (`record_issued_for_tranche`, informational)
- Sign quotes of its unit and swaps whose inputs are all on Active keysets
- Transition to Calculating (on payout trigger)

**Transition preconditions**: A `PayoutTrigger` must fire (BlockFound,
LnPayment, DifficultyRetarget, or UnitMigration at startup). The whole cohort
rotates out together and each unit gets a new Active keyset.

### Calculating

The keyset is waiting for its payout. For block-triggered keysets this means
waiting for coinbase maturity; for LN-triggered keysets the transition to
Melting is immediate since the liquidity amount is already known. Retarget and
migration keysets wait in the orphan bucket for the next payout.

**Data**:
- `trigger: PayoutTrigger` -- what caused rotation
- `started_at: u64` -- unix timestamp
- `started_at_height: u64` -- block height when rotation occurred

**Valid operations**:
- Melt: refused (not Melting yet)
- Swap: refused by the swap guard
- Transition to Orphaned (reorg detection)
- Transition to Melting (maturity reached, instant for LN, or bucket payout)

**Transition preconditions**:
- To Orphaned: block hash no longer in canonical chain (Bitcoin RPC verification)
- To Melting: `current_height - found_at_height >= coinbase_maturity_blocks` AND
  coinbase value successfully queried, OR trigger is LnPayment (instant), OR the
  keyset is in the orphan bucket when another payout is distributed

### Orphaned

The block associated with this keyset was orphaned during a chain
reorganization. The keyset's tokens stay valid, and the keyset is bucketed
with the next payout.

**Data**:
- `orphaned_at: u64` -- unix timestamp of detection
- `original_block_hash: [u8; 32]` -- the orphaned block's hash

**Valid operations**:
- Transition to Melting (when the next payout drains the orphan bucket)

**Transition preconditions**:
- Another payout is distributed (a block reaches maturity, or an LN payment
  arrives), which includes all orphan-bucket keysets as claimants.

### Melting

Tokens are redeemable. Users may melt ehash for sats at the fixed ratio
computed when this state was entered. A block-height window constrains
redemption.

**Data**:
- `ehash_to_sat_ratio: f64` -- fixed sats per ehash
- `available_sats: u64` -- this keyset's own slice of the pool
- `total_ehash: u64` -- this keyset's signed supply when the payout was made
- `min_melt_sats: u64` -- minimum redemption amount
- `entered_at: u64` -- unix timestamp
- `entered_at_height: u64` -- block height when Melting began
- `bucketed_keysets: Vec<KeysetId>` -- the other claimants of the same payout
- `paid_out_sats: u64` -- sats redeemed so far
- `redeemed_ehash: u64` -- ehash redeemed so far

**Valid operations**:
- Melt in the keyset's own unit (`reserve_melt`, `record_redemption`)
- Send exact denominations to another wallet (no swap)
- Transition to Expired (timeout)

**Transition preconditions**:
- To Expired: `current_height - entered_at_height >= melting_expiry_blocks`

### Expired

The melting window has closed. Unredeemed tokens are forfeited and unredeemed
sats are returned to the operator.

**Data**:
- `expired_at: u64` -- unix timestamp
- `unredeemed_ehash: u64` -- tokens not redeemed
- `unredeemed_sats: u64` -- sats not claimed

**Valid operations**: None. Terminal state. Inputs on an Expired keyset are
refused on every path that verifies proofs (see
[Expired Inputs](#expired-inputs)).

## Payout Triggers

Rotation is caused by one of four `PayoutTrigger` variants:

### BlockFound

Sent via `BlockFoundReport` from JDC in solo mining mode.

```rust
BlockFound {
    block_hash: [u8; 32],   // the mined block
    prev_hash: [u8; 32],    // chain tip when block was found
    found_at_height: u64,   // height counter from JDC
}
```

Requires `coinbase_maturity_blocks` confirmations (tracked via `ChainTipUpdate`
messages) before the coinbase value can be queried and the payout distributed.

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

Under `rotation_lock`, the mint reads the signed supply of the cohort and the
orphan bucket first, so a failed read aborts before any state has moved. It
then rotates every unit and pays one pool across the cohort plus the bucket.

### DifficultyRetarget

```rust
DifficultyRetarget {
    retarget_height: u64,   // height at which the retarget was detected
    new_difficulty: f64,    // new network difficulty
}
```

This trigger rotates active keysets but does **not** introduce new sats. The
outgoing keysets carry their signed supply forward via bucketing with the next
block-found or LN-payment payout.

### UnitMigration

```rust
UnitMigration {
    migrated_at: u64,       // unix timestamp of the migration
}
```

Retires an Active keyset that must not stay Active: a legacy `ehash` keyset at
the one-shot migration, or a stale Active row found by startup reconciliation.
Like a retarget there are no new sats; the keyset joins its tranche's orphan
bucket and is paid by the next payout at its tranche weight.

### Retarget detection

#### Why epoch separation matters

Issuance itself is difficulty-invariant: JDC recomputes `difficulty_ratio` against
the live network target for every share, and tranche bands are defined in ratio
space, so they rescale automatically at a retarget. A miner's share lands in the
same tranche before and after.

Redemption is not invariant. Every claimant of a payout divides one sat pool by
weighted signed supply, so a keyset spanning a retarget would pay pre- and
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

Under `rotation_lock`, the signed supply of the cohort is read, then for each
active keyset, in tranche order:

1. Skip it if it has no share-time credit and no signed supply. An empty keyset
   has no shares to protect, and rotating it would strand a dead keyset in the
   bucket and burn a CDK rotation.
2. Transition Active → Calculating with the `DifficultyRetarget` trigger.
3. Add it to the orphan bucket for its tranche.
4. Rotate a fresh CDK keyset in as Active for that unit.

A retarget keyset is thus simultaneously Calculating *and* bucketed, but it is paid
exactly once: `check_confirmations` matures only `BlockFound` triggers, so the
bucket is its only route to a payout, and the payout dedups its claimant list.

## Payout Calculation

A payout yields **one** sat pool. Its claimants are the trigger cohort (one keyset
per unit, from the same rotation) plus every keyset in the orphan bucket, across
all tranches. Each claimant `k` of tranche `i` is sized by its outstanding signed
supply `S_k`, read from CDK under `rotation_lock`:

```text
S_k            = total_issued(k) - total_redeemed(k)   // CDK keyset_amounts
fee_sats       = floor(source_amount * mint_fee_percent / 100)
pool           = source_amount - fee_sats + carry_over
weighted_total = Σ_j w_j * S_j                        // all claimants

For each claimant k:
  slice_k            = floor(pool * w_i * S_k / weighted_total)
  ehash_to_sat_ratio = slice_k / S_k
```

Where `source_amount` is either the coinbase value (block trigger) or the LN
payment amount. The fee is truncated (floor division) so sub-sat fees round in
favor of miners. Per unit, tranche `i` receives `pool * w_i * S_i / Σ_j w_j * S_j`.

Signed supply, not share-time credit, is the basis. A quote credited in one
cohort may be minted after the rotation onto the next keyset of its unit; its
work is then paid by the cohort whose keyset signed it. Blind-signed tokens count
toward `S_k`, whether issued from a quote or a swap; unminted quotes do not.
`total_issued_ehash` (credit) is kept and reported for information only.

For a 2% fee on a 1,000,000 sat coinbase with two claimants:
- Claimant A (`ehash-t0`, weight 1): S = 800,000, weighted = 800,000
- Claimant B (`ehash-t1`, weight 10): S = 40,000, weighted = 400,000
- `weighted_total = 1,200,000`, `pool = 980,000`
- A: slice 653,333, ratio 0.817
- B: slice 326,666, ratio 8.167
- The 1 sat remainder is carried over.

A claimant with zero signed supply gets a zero slice and ratio 0.0, and still
moves to Melting with the rest of the payout.

### Disjointness invariant (C2)

One payout event yields exactly one sat pool, and every claimant gets a
**disjoint** slice of it. `Σ available_sats` over all keysets written by a single
payout is at most the post-fee pool.

This is a fund-safety property, not bookkeeping. `try_record_redemption` gates a
melt on `(available_sats - paid_out_sats) >= amount` **per keyset row**, so if two
rows each carried the full pool as their `available_sats`, each could pay it out in
full and the mint would owe N× the sats it holds. Consequently:

- All claimants for one payout are distributed in a **single** call — never once
  per keyset with the same amount.
- The claimant list is deduped, so a keyset appearing in both the trigger cohort
  and the bucket receives one slice.
- A split whose slices exceed the pool is refused before anything is written.
- A payout whose cohort has already left Calculating is ignored, so a second
  delivery of the same coinbase is not paid twice.
- A payout whose cohort was orphaned after it matured is refused: that
  coinbase is gone. The cohort stays in the orphan bucket for the next payout.
- Each row's `total_ehash` is its **own** signed supply, matching its own slice, so
  `available_sats / total_ehash` equals the stored ratio and expiry reports correct
  unredeemed figures.

`bucketed_keysets` on a Melting row lists the other claimants for display in melt
quotes; it does not affect what backs the row.

### Carry-over

Sats that no claimant takes are carried into the next payout's pool
(`ehash_payout_carryover`): the floor-rounding remainder, a pool with no weighted
supply at all, a payout with no claimants, and the slice of a claimant that could
not enter Melting. The carry-over is released before the slices that consume it
are written, so a crash part-way under-pays instead of paying it twice.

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

The orphan bucket records each waiting keyset with its tranche index, and each
bucketed keyset is paid at its own tranche's weight.

When a keyset is orphaned:

1. Its state transitions to `Orphaned`.
2. Its `keyset_id` is added to the orphan bucket for its tranche index
   (persistent).
3. The bucket accumulates until the next payout (a matured block or an LN
   payment).
4. That payout adds every bucketed keyset to its claimants and splits one pool
   over their signed supply (see Payout Calculation).
5. All claimants transition to Melting with their own ratio, `available_sats`
   and `bucketed_keysets` list.
6. The orphan bucket is cleared.

Retargeted and migrated keysets wait in the same bucket.

### Chained Orphans

If a block that was expected to resolve the orphan bucket is itself orphaned,
the newly-orphaned keyset joins the bucket. The bucket continues to
accumulate until a payout finally happens. There is no limit on chain depth;
all bucketed keysets resolve together.

## Swap Guard

Every input of a swap (HTTP `POST /v1/swap`, iroh `swap`) must be on the
lifecycle-Active keyset of its unit. Otherwise the mint refuses the swap with:

```json
{"code": 12002, "detail": "keyset inactive: melt or send exact"}
```

A holder of a Calculating or Melting cohort must not swap into the active cohort
of the same unit, or they would claim a slice of the next payout and dilute its
miners. Inputs on a keyset without a lifecycle row (the legacy tombstone) or in
the legacy `ehash` unit are refused as well. The HTTP guard is an axum layer on
the exact `/v1/swap` path; it buffers at most 64 KiB (413 above) and passes a
body that does not parse as a swap request through to CDK.

Melts are exact for the same reason. NUT-08 melt change would be signed on the
unit's Active keyset, so a melt of more proofs than its quote would move the
surplus into the next cohort. `make_payment` therefore refuses, before it
reserves anything, a melt whose inputs do not add up to exactly the quote's
`ehash_amount` (ehash keysets charge no input fee and quotes carry no fee
reserve). The proofs stay unspent.

Proofs on a non-Active keyset remain usable: they can be melted while their
keyset is Melting, and wallets send them in **exact denominations only**, with
no change. A receiving wallet stores such proofs without swapping them and uses
NUT-07 checkstate to detect a double spend.

## Expired Inputs

The mint's signatory is wrapped in a `CohortSignatory`. Its `verify_proofs`
refuses any input whose keyset is lifecycle-Expired (`ExpiredKeyset`) and
delegates everything else to CDK. Because every path that spends proofs verifies
them (swap, melt), an Expired cohort can neither be redeemed nor moved into a
live one. Keysets without a lifecycle row are left to CDK's own checks.

## Melting Window

The melting window is measured in blocks. Default duration is 2016 blocks
(about 2 weeks, one difficulty epoch), configured via `melting_expiry_blocks`.

During the window:
- `remaining_sats = available_sats - paid_out_sats`
- A melt quote must be in the keyset's own unit (a legacy keyset melts in
  `ehash`, a tranche keyset in `ehash-t{i}`)
- Each redemption checks `sat_amount <= remaining_sats`
- Each redemption checks `sat_amount >= min_melt_sats`
- `paid_out_sats` and `redeemed_ehash` are incremented atomically

The window ends at `entered_at_height + melting_expiry_blocks`. After expiry the
keyset transitions to Expired and no further redemptions are accepted.

## Expiry

When a keyset expires:
- `unredeemed_ehash = total_ehash - redeemed_ehash`
- `unredeemed_sats = available_sats - paid_out_sats`
- Unredeemed tokens are permanently forfeited (no recovery)
- Unredeemed sats are returned to the mint operator

Expiry is checked by the periodic maintenance task and by explicit calls to
`check_expiry()`.

## Legacy Unit Migration

Mints that predate tranche units kept every tranche in the single `ehash` unit,
with one Active keyset per tranche. At startup the daemon runs, in order:

1. **`migrate_legacy_units`** (one shot, under `rotation_lock`). Every Active
   lifecycle row in the `ehash` unit moves to Calculating with a
   `UnitMigration` trigger and joins its tranche's orphan bucket. Rows in other
   states keep their state and ratio. The run is recorded in `ehash_meta`
   (`legacy_units_migrated`), so it never runs again.
2. **`reconcile_units`** (every start, under `rotation_lock`). For each tranche
   it makes the Active lifecycle row equal CDK's active keyset of `ehash-t{i}`:
   - row and CDK agree: nothing to do;
   - an Active row CDK no longer signs on is retired with `UnitMigration` and
     bucket-forwarded;
   - CDK's keyset has no row yet (a crash between the CDK rotation and the
     lifecycle write): it is adopted;
   - CDK's keyset already has a non-Active row, or CDK has none: the unit is
     rotated and the new keyset adopted.
3. **`tombstone_legacy_unit`**. The `ehash` unit is rotated once onto a keyset
   whose `final_expiry` is already in the past (`now - 1`, since CDK's expiry
   check is strict). CDK then refuses every output in `ehash`: no legacy mint
   and no legacy swap. The tombstone has no lifecycle row. The builder never
   rotates a unit whose active keyset is expired, so the tombstone persists and
   the step is a no-op on later starts.

Startup is fail-closed: a failure in any of these steps aborts it. Legacy proofs
are then melt-only in the `ehash` unit, in exact amounts, until their keyset
reaches Expired. Unminted legacy quotes can no longer be minted.

## Configuration

All fields of `KeysetLifecycleConfig` with types and defaults:

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `coinbase_maturity_blocks` | `u64` | `100` | Confirmations required before coinbase is spendable (Bitcoin consensus rule) |
| `melting_expiry_blocks` | `u64` | `2016` | Melting window duration in blocks (about 2 weeks) |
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
- `split_weighted_pool(available_sats, tranche_issuances, tranche_weights)` --
  the same split on an already fee-deducted pool (used by the payout path)

## Maintenance

The `KeysetLifecycleManager::run_maintenance()` method performs periodic
housekeeping. It should be called from a background task at
`state_check_interval_secs` intervals.

Each maintenance cycle:

1. **Expiry check**: Scan Melting keysets for an exceeded window, transition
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
| `ehash_keysets` | One row per keyset: `keyset_id`, `state`, `unit` (`ehash-t{i}`, or `ehash` for legacy rows), `tranche_index`, `total_issued_ehash` (credit), `created_at`, `notes` |
| `ehash_keyset_calculating` | Trigger and start time/height of Calculating keysets |
| `ehash_keyset_orphaned` | Detection time and block hash of Orphaned keysets |
| `ehash_keyset_melting` | Ratio, own slice (`available_sats`), own supply (`total_ehash`), min melt, entry time/height, paid-out and redeemed totals |
| `ehash_keyset_bucketed` | The other claimants of each Melting keyset's payout |
| `ehash_keyset_expired` | Expiry time and unredeemed ehash/sats |
| `ehash_orphan_bucket` | Keysets awaiting the next payout, with their tranche index |
| `ehash_payout_carryover` | Single row (`id = 1`): sats carried into the next payout |
| `ehash_melt_redemptions` | One row per melt quote: reserved amounts and how the payout ended |
| `ehash_meta` | Key/value flags, e.g. `legacy_units_migrated` for the one-shot migration |
| `ehash_chain_tips` | `(height, prev_hash, n_bits)` — recent tips; pruned to the last 200 |
| `ehash_chain_epoch` | Single row (`id = 1`): last observed nBits, the height it was seen at, and a timestamp |

The `unit` column was added with a default of `'ehash'`, so rows written by a mint
from before tranche units backfill to the legacy unit. Signed supply is not stored
here: it is read from CDK's own tables when a payout is distributed.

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
