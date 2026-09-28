# Token Economics

## ehash Units

ehash is a family of custom `CurrencyUnit`s within the Cashu Development Kit (CDK),
one per difficulty tranche. They are **not** bitcoin-denominated. One ehash
represents a unit of proof-of-work contribution to the mining pool. Tokens are only
convertible to satoshis during a keyset's Melting window, at a fixed ratio computed
when the keyset transitions to that state.

| Unit        | Tranche          | Role                                            |
|-------------|------------------|-------------------------------------------------|
| `ehash-t0`  | 0 (Iron)         | Shares whose difficulty ratio lands in tranche 0 |
| `ehash-t1`  | 1 (Bronze)       | ... tranche 1                                   |
| `ehash-t{i}`| i                | ... tranche i (Silver, Gold, Firstfruit with the defaults) |
| `ehash`     | legacy           | Tokens from mints that predate tranche units. Melt only |

The unit name is derived from the tranche index, never configured. CDK derives each
unit's keys from its name, so renaming a unit would re-key it and strand its proofs.
Tier labels (Iron ... Firstfruit) are display-only metadata served by
`/v1/tranches`.

Each unit has exactly one active keyset. Swaps cannot cross units, and CDK refuses
to sign a quote's outputs in any unit but the quote's own, so tranches stay
isolated from issuance to redemption.

**Luck passthrough.** A share is quoted in the unit of the tranche its difficulty
ratio lands in, whatever the miner's hashrate. A small miner who submits a lucky
high-difficulty share receives that tranche's tokens.

This decoupling means ehash balances have no intrinsic sat value until a payout event
occurs. The eventual exchange rate depends on pool luck, block rewards, and the
weighted supply outstanding in each unit when the payout is made.

## Issuance Formula

When the JDC reports a valid share, the mint looks up the corresponding difficulty
tranche and creates a pre-paid quote in that tranche's unit with amount:

```
tranche    = lookup_band(difficulty_ratio)   // floor <= ratio < ceiling
normalized = clamp((difficulty_ratio - floor) / (ceiling - floor), 0, 1)
amount     = normalized * tranche.base_reward * multiplier
unit       = ehash-t{tranche_index}
```

| Parameter          | Description                                                       |
|--------------------|-------------------------------------------------------------------|
| `difficulty_ratio` | `share_difficulty / network_difficulty` (pre-computed by JDC, f64)|
| `tranche`          | The band whose `[floor, ceiling)` contains `difficulty_ratio`     |
| `normalized`       | Position of the ratio inside its band, in `[0, 1]`                |
| `base_reward`      | Per-tranche maximum ehash per share (u64)                         |
| `multiplier`       | 1 for regular shares; `block_bonus_multiplier` for block finders  |

A floor of **1 ehash** is enforced for any share inside a band, so a share at the
floor earns 1 and a share near the ceiling earns about `base_reward`. A ratio above
the top ceiling is clamped into the top tranche. Shares below the lowest floor are
not quoted one by one: a sub-floor accumulator aggregates them until they add up to
a tranche-0 entry.

Weight is **not** applied at issuance. It is applied once, at payout.

## Difficulty Tranches

Tranches are config-driven arrays of bands that partition the difficulty ratio space.
Each tranche has its own unit and its own active keyset; all of them are live at the
same time.

```rust
struct TrancheConfig {
    floor: f64,        // inclusive lower bound of ratio
    ceiling: f64,      // exclusive upper bound of ratio
    base_reward: u64,  // maximum ehash per share in this band
    weight: u64,       // redemption weight (higher = larger pool share)
}
```

### Design Principles

- **Relative to network difficulty**: The `difficulty_ratio` from JDC is already
  normalized (`share_difficulty / network_difficulty`), so tranches are
  network-agnostic.
- **Higher tranches have lower base_reward**: As miners approach network difficulty,
  per-share reward decreases. This creates supply compression -- fewer ehash are
  minted per unit of work at higher difficulty levels.
- **Weights control redemption value**: Higher-weight tranches receive a larger share
  of the sat pool per outstanding token, compensating for lower issuance volume.

### Default Configuration

| Tranche | Unit       | Label      | floor | ceiling | base_reward | weight |
|---------|------------|------------|-------|---------|-------------|--------|
| 0       | `ehash-t0` | Iron       | 1e-10 | 1e-7    | 100         | 1      |
| 1       | `ehash-t1` | Bronze     | 1e-7  | 1e-4    | 50          | 10     |
| 2       | `ehash-t2` | Silver     | 1e-4  | 1e-1    | 25          | 100    |
| 3       | `ehash-t3` | Gold       | 1e-1  | 1.0     | 10          | 1,000  |
| 4       | `ehash-t4` | Firstfruit | 1.0   | 10.0    | 5           | 10,000 |

### Changing the Configuration

- Adding tranches at the top is allowed; each new tranche gets a new unit.
- Startup refuses a config with fewer tranches than `1 + max(tranche_index)` over the
  lifecycle rows that have not expired, since those units still hold live tokens.
- Editing floor, ceiling, base_reward or weight only affects future quotes and
  payouts.

## Difficulty Ratio Semantics

The difficulty ratio expresses how much work a share represents relative to the current
network difficulty. Examples with the default tranches:

| Miner scenario                 | Ratio   | Tranche / unit      | Ehash earned |
|--------------------------------|---------|---------------------|--------------|
| Weak share                     | 1e-9    | 0 / `ehash-t0`      | 1            |
| Near the top of Iron           | 9.9e-8  | 0 / `ehash-t0`      | 99           |
| Halfway through Silver         | 0.05    | 2 / `ehash-t2`      | 12           |
| Full network difficulty share  | 1.0     | 4 / `ehash-t4`      | 1 (floor)    |
| Firstfruit share finding a block | 5.5   | 4 / `ehash-t4`      | 250 (with 100x bonus) |

The block bonus rewards miners who stay connected through block discovery events.

### Across a Difficulty Retarget

Issuance is difficulty-invariant by construction. JDC recomputes `difficulty_ratio`
against the live network target for every share, and tranche bands are defined in
ratio space, so they rescale automatically at a retarget. The same hardware doing the
same work earns the same ehash before and after — no reconfiguration, no cliff.

Redemption is where the epoch matters. All claimants of a payout divide one sat pool
by weighted outstanding supply, so a keyset spanning a retarget would pay both epochs
at the same rate — even though a ratio of 1.0 after a +5% retarget is 5% more
absolute work than the same ratio before it. Pre- and post-retarget shares must
therefore never share a keyset.

The mint enforces this by rotating every active keyset forward when it detects a
retarget: the outgoing keyset stops signing and waits in the bucket for the next
payout, while a fresh keyset in the same unit signs the new epoch's tokens. See
[keyset-lifecycle.md](keyset-lifecycle.md) for detection and rotation details.

## Quote Lifecycle

Shares produce Cashu NUT mint quotes. The lifecycle is:

```
UNPAID --> PAID --> ISSUED
```

1. **Share arrives** - JDC sends `ShareReport` over Sv2 to the mint.
2. **Quote created as PAID** - Unlike standard Cashu (where quotes start UNPAID awaiting
   payment), ehash quotes are immediately marked PAID because the proof-of-work *is* the
   payment. The quote's unit is the share's tranche unit.
3. **Miner redeems** - The wallet signs outputs on the active keyset of `quote.unit`
   (there is only one, so the wallet has nothing to choose). Quote transitions to
   ISSUED.
4. **Expiry** - Unredeemed quotes expire after `quote_expiry_secs` (default 24 hours).

Quotes are keyed to the miner's compressed public key (33 bytes). Duplicate shares
(same `share_hash`) are rejected by the mint's deduplication set.

A quote credited before a rotation may be minted after it, onto the next keyset of
the same unit. That is why payouts are sized by **signed supply**, not by share-time
credit (below): the work of a quote is paid by the cohort whose keyset signs it.
Quotes that are never minted do not dilute any cohort.

## Redemption: Weight at Payout over Signed Supply

A payout event (a matured block, or an inbound LN payment) yields **one** sat pool,
shared by every claimant: the rotating cohort (one keyset per unit) plus every keyset
waiting in the orphan bucket. Each claimant `k` in tranche `i` is sized by its
outstanding signed supply:

```
S_k            = total_issued(k) - total_redeemed(k)   // CDK keyset_amounts
fee_sats       = floor(source_sats * mint_fee_percent / 100)
pool           = source_sats - fee_sats + carry_over
weighted_total = Σ_j w_j * S_j                        // over all claimants

For each claimant k (weight w_i of its tranche):
  slice_k = floor(pool * w_i * S_k / weighted_total)
  ratio_k = slice_k / S_k                             // sats per ehash
```

Where `source_sats` is either:
- The coinbase reward (block-found trigger, after coinbase maturity), or
- An inbound Lightning payment (LN trigger, immediate).

Summed per unit, tranche `i` receives `pool * w_i * S_i / Σ_j w_j * S_j`, and the
rate per token is `pool * w_i / Σ_j w_j * S_j`. Higher-weight tranches receive
proportionally more sats per ehash, rewarding miners who contributed harder shares.

Signed supply is read under the mint's `rotation_lock` when the payout is
distributed. CDK stops signing on a keyset once it rotates, so the cohort's supply
cannot grow after the read. `total_issued_ehash` (share-time credit) is still
recorded and reported by the lifecycle API, but it is informational only.

Each ratio is **immutable** for the lifetime of its Melting window. A miner melting
`N` ehash from keyset `k` receives:

```
payout_sats = floor(N * ratio_k)
```

Subject to `default_min_melt_sats` minimum per operation, and to what is left of the
keyset's own slice.

### C2: Disjoint Slices

The slices of one payout are disjoint, and they sum to at most the post-fee pool.
Claimants are deduplicated before the split (a keyset in both the cohort and the
bucket gets one slice), and a split that would exceed the pool is refused before
any state is written. A claimant with zero supply gets a zero slice and still moves
to Melting.

### Carry-over

Sats that no claimant takes are never dropped: the floor-rounding remainder, a pool
with no weighted supply at all, and the slice of a claimant that could not enter
Melting are carried into the next payout's pool.

### Example

A 1,000,000 sat payout with a 2% fee (pool 980,000) and two claimants:

| Claimant | Unit       | weight | S (signed) | w * S     | slice   | ratio |
|----------|------------|--------|------------|-----------|---------|-------|
| A        | `ehash-t0` | 1      | 800,000    | 800,000   | 653,333 | 0.817 |
| B        | `ehash-t1` | 10     | 40,000     | 400,000   | 326,666 | 8.167 |
| **Total**|            |        |            | 1,200,000 | 979,999 |       |       |

Tranche-1 holders earn 10x the sat-per-ehash rate of tranche-0 holders, their weight
ratio. The 1 sat rounding remainder is carried over.

## Legacy `ehash` Drain

Mints that predate tranche units issued every tranche in the single `ehash` unit,
spread over one keyset per tranche per cohort. Those tokens stay redeemable until
they drain:

1. **Migration (one shot).** At the first start of a tranche-unit mint, every Active
   legacy keyset moves to Calculating with a `UnitMigration` trigger and joins its
   tranche's orphan bucket. The next payout pays it from its signed supply at its
   tranche weight, like any other claimant. Legacy keysets in other states keep
   their state and ratio.
2. **Tombstone.** The `ehash` unit is rotated once more onto a keyset that is already
   expired. CDK then signs nothing in `ehash`: no legacy mint and no legacy swap is
   possible, which closes cross-tranche laundering inside the legacy unit. Unminted
   legacy quotes can no longer be minted.
3. **Melt only.** Legacy proofs melt in the `ehash` unit at their keyset's ratio, and
   only in that unit. Wallets send them in exact denominations only, with no change,
   until the keyset reaches Expired.

Both steps are recorded in the mint database and run only once.

## Economic Properties

**Variance exposure**: Miners bear variance risk. The ehash:sat ratio depends on how
much bitcoin a payout brings (pool luck / LN inflows) relative to the weighted supply
outstanding. Good luck periods yield higher ratios; bad luck yields lower.

**No cross-cohort dilution**: Tokens from a Calculating or Melting keyset cannot be
swapped into the active keyset of their unit (the mint refuses the swap), so a holder
of a poor-ratio cohort cannot claim a slice of the next one.

**Operator revenue**: The `mint_fee_percent` (default 2%) is deducted before ratio
calculation. This is the mint operator's guaranteed margin on every payout event.

**Block bonus incentive**: The `block_bonus_multiplier` (default 100x) rewards miners
who contribute the share that solves a block. This incentivizes continuous connection
rather than hop-mining.

**Forfeiture**: Tokens not redeemed before the Melting window expires (default 2016
blocks, about 2 weeks) are forfeited. The corresponding sats remain with the operator.
This creates a natural incentive for miners to redeem promptly and a secondary revenue
stream for operators.

**Privacy**: Cashu's blind signature scheme means the mint cannot link token redemption
to the original share submission. Miners gain payment privacy that traditional pools
cannot offer. The unit does reveal the tranche a token was issued in.

## Comparison to Traditional Pool Payout Methods

| Property              | ehash              | PPLNS              | PPS               | FPPS              |
|-----------------------|--------------------|--------------------|-------------------|-------------------|
| Variance exposure     | Miner (per keyset) | Miner (smoothed)   | Pool              | Pool              |
| Minimum payout        | 1000 sats default  | Pool-defined       | Pool-defined      | Pool-defined      |
| Payment privacy       | Yes (blind sigs)   | No                 | No                | No                |
| Custody model         | Bearer tokens      | Custodial balance  | Custodial balance | Custodial balance |
| Payout timing         | On melt (miner)    | On block/schedule  | Daily/scheduled   | Daily/scheduled   |
| Fee transparency      | On-chain verifiable| Opaque             | Opaque            | Opaque            |
| Block bonus           | Configurable       | Implicit (PPLNS)   | None              | None              |
| Token transferability | Yes (Cashu send)   | No                 | No                | No                |

## Default Parameters

| Parameter                  | Default       | Description                                        |
|----------------------------|---------------|----------------------------------------------------|
| `block_bonus_multiplier`   | 100           | Multiplier for block-finding shares                |
| `quote_expiry_secs`        | 86,400 (24h)  | Time before unredeemed quotes expire               |
| `mint_fee_percent`         | 2.0           | Operator fee deducted before ratio calculation     |
| `default_min_melt_sats`    | 1,000         | Minimum sats per melt operation                    |
| `melting_expiry_blocks`    | 2,016 blocks  | Melting window before forfeiture (one difficulty epoch) |
| `coinbase_maturity_blocks` | 100           | Blocks before coinbase funds become spendable      |
| `ln_liquidity_threshold`   | 1,000,000     | Sats of inbound LN required to trigger rotation    |
| `tranches`                 | 5 bands (see above) | Array of tranche definitions; tranche `i` is unit `ehash-t{i}` |
| `tranche.floor`            | —             | Inclusive lower bound of difficulty ratio band      |
| `tranche.ceiling`          | —             | Exclusive upper bound of difficulty ratio band      |
| `tranche.base_reward`      | —             | Maximum ehash per share in the tranche             |
| `tranche.weight`           | —             | Redemption weight (u64; controls sat pool allocation) |
| `retarget_detection_enabled` | true        | Rotate keysets forward at a difficulty retarget    |
| `retarget_require_epoch_boundary` | true   | Only retarget at `height % 2016 == 0` (false only on testnet3) |
| `retarget_poll_interval_secs` | 600         | Bitcoin RPC chain-tip poll interval for retarget detection |
