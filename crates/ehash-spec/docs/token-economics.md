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

When the JDC reports a valid share, the mint creates a pre-paid quote with amount:

```
amount = difficulty_ratio * base_reward * multiplier
```

| Parameter          | Description                                                       |
|--------------------|-------------------------------------------------------------------|
| `difficulty_ratio` | `share_difficulty / network_difficulty` (pre-computed by JDC, f64)|
| `base_reward`      | Configurable reward for a share at network difficulty (u64)       |
| `multiplier`       | 1 for regular shares; `block_bonus_multiplier` for block finders  |

A floor of **1 ehash** is enforced for any valid share, regardless of how small the
computed amount would be. Zero and negative difficulty ratios also yield the minimum.

```rust
let base_amount = difficulty_ratio * (base_reward as f64);
let amount = if block_found {
    base_amount * (block_bonus_multiplier as f64)
} else {
    base_amount
};
let final_amount = (amount.round() as u64).max(1);
```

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

## Redemption: ehash to sat Ratio

When a keyset transitions from CALCULATING to MELTING, the payout ratio is fixed:

```
fee_sats       = source_sats * mint_fee_percent / 100
available_sats = source_sats - fee_sats
total_ehash    = keyset_issued + sum(bucketed_orphan_issued)
ehash_to_sat   = available_sats / total_ehash
```

Where `source_sats` is either:
- The coinbase reward (block-found trigger, after 100-block maturity), or
- An inbound Lightning payment (LN trigger, immediate).

This ratio is **immutable** for the lifetime of the Melting window. Every melt
operation during that window uses the same `ehash_to_sat` rate.

A miner melting `N` ehash receives:

```
payout_sats = floor(N * ehash_to_sat)
```

Subject to `default_min_melt_sats` minimum per operation.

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
| `base_reward`              | 1,000,000     | Ehash per share at network difficulty              |
| `block_bonus_multiplier`   | 100           | Multiplier for block-finding shares                |
| `quote_expiry_secs`        | 86,400 (24h)  | Time before unredeemed quotes expire               |
| `mint_fee_percent`         | 2.0           | Operator fee deducted before ratio calculation     |
| `default_min_melt_sats`    | 1,000         | Minimum sats per melt operation                    |
| `melting_duration_secs`    | 1,209,600 (2w)| Duration of the Melting window before forfeiture   |
| `coinbase_maturity_blocks` | 100           | Blocks before coinbase funds become spendable      |
| `ln_liquidity_threshold`   | 1,000,000     | Sats of inbound LN required to trigger rotation    |
