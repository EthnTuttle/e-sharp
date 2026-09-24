# Token Economics

## ehash as a Unit

ehash is a custom `CurrencyUnit` within the Cashu Development Kit (CDK). It is **not**
bitcoin-denominated. One ehash represents a unit of proof-of-work contribution to the
mining pool. Tokens are only convertible to satoshis during a keyset's Melting window,
at a fixed ratio computed when the keyset transitions to that state.

This decoupling means ehash balances have no intrinsic sat value until a payout event
occurs. The eventual exchange rate depends on pool luck, block rewards, and total
issuance during the keyset's active period.

## Issuance Formula

When the JDC reports a valid share, the mint looks up the corresponding difficulty
tranche and creates a pre-paid quote with amount:

```
tranche = lookup_band(difficulty_ratio)   // floor <= ratio < ceiling
delta   = difficulty_ratio - tranche.floor
amount  = delta * tranche.base_reward * multiplier
```

| Parameter          | Description                                                       |
|--------------------|-------------------------------------------------------------------|
| `difficulty_ratio` | `share_difficulty / network_difficulty` (pre-computed by JDC, f64)|
| `tranche`          | The band whose `[floor, ceiling)` contains `difficulty_ratio`     |
| `delta`            | Distance of the ratio above the tranche floor                     |
| `base_reward`      | Per-tranche configurable reward scaling factor (u64)              |
| `multiplier`       | 1 for regular shares; `block_bonus_multiplier` for block finders  |

A floor of **1 ehash** is enforced for any valid share, regardless of how small the
computed amount would be. Zero and negative difficulty ratios also yield the minimum.

```rust
let tranche = config.lookup_band(difficulty_ratio);
let delta = difficulty_ratio - tranche.floor;
let base_amount = delta * (tranche.base_reward as f64);
let amount = if block_found {
    base_amount * (block_bonus_multiplier as f64)
} else {
    base_amount
};
let final_amount = (amount.round() as u64).max(1);
```

## Difficulty Tranches

Tranches are config-driven arrays of bands that partition the difficulty ratio space.
Each tranche defines a keyset that is active simultaneously with the others; a share
is issued against the keyset corresponding to the tranche it falls into.

```rust
struct DifficultyTranche {
    floor: f64,        // inclusive lower bound of ratio
    ceiling: f64,      // exclusive upper bound of ratio
    base_reward: u64,  // reward scaling factor for this band
    weight: f64,       // redemption weight (higher = larger pool share)
}
```

### Design Principles

- **Relative to network difficulty**: The `difficulty_ratio` from JDC is already
  normalized (`share_difficulty / network_difficulty`), so tranches are
  network-agnostic.
- **Higher tranches have lower base_reward**: As miners approach network difficulty,
  per-unit reward decreases. This creates supply compression -- fewer ehash are
  minted per unit of work at higher difficulty levels.
- **Weights control redemption value**: Higher-weight tranches receive a larger share
  of the sat pool during payout, compensating for lower issuance volume.

### Default Configuration

A single-tranche configuration is the default, preserving backward compatibility:

| floor  | ceiling | base_reward | weight |
|--------|---------|-------------|--------|
| 0.0    | 1.0     | 1,000,000   | 1      |

### Example: 4-Tranche Configuration

```toml
[[difficulty_tranches]]
floor = 0.0001
ceiling = 0.001
base_reward = 1_000_000
weight = 1.0

[[difficulty_tranches]]
floor = 0.001
ceiling = 0.01
base_reward = 500_000
weight = 2.0

[[difficulty_tranches]]
floor = 0.01
ceiling = 0.1
base_reward = 100_000
weight = 4.0

[[difficulty_tranches]]
floor = 0.1
ceiling = 1.0
base_reward = 10_000
weight = 8.0
```

With this config, a share at ratio `0.005` lands in tranche 2:
- `delta = 0.005 - 0.001 = 0.004`
- `amount = 0.004 * 500_000 = 2,000 ehash`

A share at ratio `0.05` lands in tranche 3:
- `delta = 0.05 - 0.01 = 0.04`
- `amount = 0.04 * 100_000 = 4,000 ehash`

## Difficulty Ratio Semantics

The difficulty ratio expresses how much work a share represents relative to the current
network difficulty. Examples with default `base_reward = 1_000_000`:

| Miner scenario                    | Ratio   | Block found | Ehash earned    |
|-----------------------------------|---------|-------------|-----------------|
| 1/1000th of network difficulty    | 0.001   | No          | 1,000           |
| 1/100th of network difficulty     | 0.01    | No          | 10,000          |
| Full network difficulty share     | 1.0     | No          | 1,000,000       |
| Full difficulty + finds block     | 1.0     | Yes         | 100,000,000     |
| Very weak share (1e-12)           | 1e-12   | No          | 1 (floor)       |

The block bonus rewards miners who stay connected through block discovery events.

### Across a Difficulty Retarget

Issuance is difficulty-invariant by construction. JDC recomputes `difficulty_ratio`
against the live network target for every share, and tranche bands are defined in
ratio space, so they rescale automatically at a retarget. The same hardware doing the
same work earns the same ehash before and after — no reconfiguration, no cliff.

Redemption is where the epoch matters. All keysets in a payout round divide one sat
pool by weighted issued ehash, so a keyset spanning a retarget would pay both epochs
at the same rate — even though a ratio of 1.0 after a +5% retarget is 5% more
absolute work than the same ratio before it. Pre- and post-retarget shares must
therefore never share a payout pool.

The mint enforces this by rotating every active keyset forward when it detects a
retarget: the outgoing keyset stops accruing and waits in the bucket for the next
payout, while a fresh keyset accrues the new epoch's shares. See
[keyset-lifecycle.md](keyset-lifecycle.md) for detection and rotation details.

## Quote Lifecycle

Shares produce Cashu NUT mint quotes. The lifecycle is:

```
UNPAID --> PAID --> ISSUED
```

1. **Share arrives** - JDC sends `ShareReport` over Sv2 to the mint.
2. **Quote created as PAID** - Unlike standard Cashu (where quotes start UNPAID awaiting
   payment), ehash quotes are immediately marked PAID because the proof-of-work *is* the
   payment.
3. **Miner redeems** - The CLI calls the mint's NUT endpoints to swap the quote for
   blinded tokens. Quote transitions to ISSUED.
4. **Expiry** - Unredeemed quotes expire after `quote_expiry_secs` (default 24 hours).

Quotes are keyed to the miner's compressed public key (33 bytes). Duplicate shares
(same `share_hash`) are rejected by the mint's deduplication set.

## Redemption: Weighted Tranche Ratios

When keysets transition from CALCULATING to MELTING, each tranche keyset receives
an independent `ehash_to_sat` ratio computed via weighted pool allocation:

```
fee_sats        = source_sats * mint_fee_percent / 100
available_sats  = source_sats - fee_sats
weighted_total  = Σ(weight_i * issued_ehash_i)   // sum over all active tranches

For each tranche keyset i:
  pool_share_i      = (weight_i * issued_ehash_i) / weighted_total
  tranche_available = floor(pool_share_i * available_sats)
  ratio_i           = tranche_available / issued_ehash_i
```

Where `source_sats` is either:
- The coinbase reward (block-found trigger, after 100-block maturity), or
- An inbound Lightning payment (LN trigger, immediate).

All tranche ratios sum to consume the full `available_sats` pool (modulo rounding).
Higher-weight tranches receive proportionally more sats per ehash, rewarding miners
who contributed harder shares.

Each ratio is **immutable** for the lifetime of its Melting window. A miner melting
`N` ehash from tranche `i` receives:

```
payout_sats = floor(N * ratio_i)
```

Subject to `default_min_melt_sats` minimum per operation.

### Example

Given a 2-tranche setup after a block find (1,000,000 source sats, 2% fee):

| Tranche | weight | issued_ehash | weighted     | pool_share | available | ratio   |
|---------|--------|--------------|--------------|------------|-----------|---------|
| 1       | 1.0    | 800,000      | 800,000      | 0.333      | 326,666   | 0.408   |
| 2       | 2.0    | 400,000      | 800,000      | 0.667      | 653,333   | 1.633   |
| **Total** |      |              | 1,600,000    | 1.000      | 980,000   |         |

Tranche-2 miners earn ~4x the sat-per-ehash rate despite receiving fewer tokens,
because their weight (2.0) amplifies their pool share.

## Economic Properties

**Variance exposure**: Miners bear variance risk. The ehash:sat ratio depends on how
much bitcoin the keyset accumulates (pool luck / LN inflows) relative to total ehash
issued. Good luck periods yield higher ratios; bad luck yields lower.

**Operator revenue**: The `mint_fee_percent` (default 2%) is deducted before ratio
calculation. This is the mint operator's guaranteed margin on every payout event.

**Block bonus incentive**: The `block_bonus_multiplier` (default 100x) rewards miners
who contribute the share that solves a block. This incentivizes continuous connection
rather than hop-mining.

**Forfeiture**: Tokens not redeemed before the Melting window expires (default 2 weeks)
are forfeited. The corresponding sats remain with the operator. This creates a natural
incentive for miners to redeem promptly and a secondary revenue stream for operators.

**Privacy**: Cashu's blind signature scheme means the mint cannot link token redemption
to the original share submission. Miners gain payment privacy that traditional pools
cannot offer.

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
| `base_reward`              | 1,000,000     | Ehash per share at network difficulty (single-tranche default) |
| `block_bonus_multiplier`   | 100           | Multiplier for block-finding shares                |
| `quote_expiry_secs`        | 86,400 (24h)  | Time before unredeemed quotes expire               |
| `mint_fee_percent`         | 2.0           | Operator fee deducted before ratio calculation     |
| `default_min_melt_sats`    | 1,000         | Minimum sats per melt operation                    |
| `melting_expiry_blocks`    | 2,016 blocks  | Melting window before forfeiture (one difficulty epoch) |
| `coinbase_maturity_blocks` | 100           | Blocks before coinbase funds become spendable      |
| `ln_liquidity_threshold`   | 1,000,000     | Sats of inbound LN required to trigger rotation    |
| `difficulty_tranches`      | Single band `[0.0, 1.0)` | Array of tranche definitions             |
| `tranche.floor`            | 0.0           | Inclusive lower bound of difficulty ratio band      |
| `tranche.ceiling`          | 1.0           | Exclusive upper bound of difficulty ratio band      |
| `tranche.base_reward`      | 1,000,000     | Reward scaling factor for the tranche              |
| `tranche.weight`           | 1.0           | Redemption weight (controls sat pool allocation)   |
| `retarget_detection_enabled` | true        | Rotate keysets forward at a difficulty retarget    |
| `retarget_require_epoch_boundary` | true   | Only retarget at `height % 2016 == 0` (false only on testnet3) |
| `retarget_poll_interval_secs` | 600         | Bitcoin RPC chain-tip poll interval for retarget detection |
