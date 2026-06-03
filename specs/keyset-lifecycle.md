# Keyset Lifecycle Specification

> **Note**: The authoritative version of this specification is now maintained in the [ehash-spec](../crates/ehash-spec/) crate and rendered as rustdoc. This file is kept for reference but may be outdated.

## Overview

This document specifies the keyset lifecycle system for ehash, enabling miners to redeem ehash tokens for sats through two payout mechanisms:

1. **Block Found**: Pool finds a block → 100-block coinbase maturity → payout available
2. **LN Payment**: Inbound Lightning payment to mint → immediate payout available

## Design Goals

1. **State machine** for keyset lifecycle (ACTIVE → CALCULATING → MELTING → EXPIRED)
2. **Two payout triggers**: Block found (100 blocks) or LN payment (≥ threshold)
3. **Orphan handling** with bucket chaining
4. **Fixed ehash:sat ratio** calculated per keyset when entering CALCULATING
5. **Configurable minimum melt** per keyset
6. **Extensible** for future Ark/market integration

## Solo Mining vs Pool Mining

ehash supports two operational modes with different payout mechanisms:

### Solo Mining Mode

When JDC is solo mining (no upstream Pool connection):
- JDC connects to Template Provider directly
- JDC receives coinbase rewards directly
- Payout triggers:
  1. **Block Found**: BlockFoundReport → 100 confirmations → coinbase query → MELTING
  2. **LN Payment**: Inbound BOLT12 payment ≥ threshold → instant MELTING

Messages sent to mint:
- ✅ ShareReport (regular shares)
- ✅ BlockFoundReport (when block found)
- ✅ ChainTipUpdate (on each SetNewPrevHash)

### Pool Mining Mode

When JDC connects to an upstream Pool:
- Pool receives coinbase rewards
- JDC receives pool payouts (PPLNS/PPS/etc.)
- Payout triggers:
  1. **LN Payment**: Inbound BOLT12 payment ≥ threshold → instant MELTING
  2. **On-chain Payment**: Manual funding of mint wallet

Messages sent to mint:
- ✅ ShareReport (regular shares)
- ❌ BlockFoundReport (NOT sent - Pool gets coinbase, not JDC)
- ❌ ChainTipUpdate (NOT sent - no coinbase maturity to track)

### Mode Switching

JDC automatically falls back to solo mining if Pool connection is lost:
- Connection lost → `JdMode::SoloMining`
- Starts sending BlockFoundReport and ChainTipUpdate
- Reconnects to Pool → Back to pool mining mode
- Stops sending BlockFoundReport and ChainTipUpdate

## State Machine

```
                         [Block Found]
ACTIVE ─────────────────────────────────────────> CALCULATING
   │                                                   │
   │                                                   │ [Orphaned]
   │                                                   v
   │                                               ORPHANED ──┐
   │                                                   ^      │
   │                                                   │      │ [chain]
   │                                                   └──────┘
   │                                                   │
   │ [LN Payment ≥ threshold]                          │ [100 blocks OR instant for LN]
   │                                                   │
   └────────────────> CALCULATING ─────────────────────┴──> MELTING ──> EXPIRED
                      (instant for LN)                         │
                                                               │ [timeout]
                                                               v
                                                           EXPIRED
```

### State Definitions

#### ACTIVE
- Only one keyset is ACTIVE at a time
- Mint issues new tokens against this keyset
- Tracks `total_issued_ehash`

#### CALCULATING
- Computing payout ratio
- For block trigger: waiting for 100 confirmations, then query coinbase value
- For LN trigger: instant (liquidity amount already known)
- Calculates: `ehash_to_sat_ratio = (available_sats - fee) / total_ehash`

#### ORPHANED
- Block was orphaned (detected via reorg)
- Tokens bucket with next confirmed block
- Chained orphans accumulate until a block confirms
- All orphaned keysets in bucket share the next block's payout

#### MELTING
- Users can redeem tokens for sats at fixed ratio
- Time-limited window (configurable, default 2 weeks)
- Tracks remaining `available_sats` and `redeemed_ehash`

#### EXPIRED
- Redemption window closed
- Unredeemed tokens forfeited
- Unredeemed sats returned to pool/operator

## State Types

```rust
/// Keyset lifecycle state
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum KeysetState {
    /// Actively issuing tokens. Only one keyset is ACTIVE at a time.
    Active,
    
    /// Computing payout ratio. Waiting for:
    /// - Block: 100 confirmations + coinbase query
    /// - LN: instant (already have liquidity)
    Calculating {
        trigger: PayoutTrigger,
        started_at: u64,
        started_at_height: u64,
    },
    
    /// Block was orphaned. Tokens bucket with next confirmed block.
    Orphaned {
        orphaned_at: u64,
        original_block_hash: [u8; 32],
    },
    
    /// Users can redeem tokens for sats at fixed ratio.
    Melting {
        /// Sats per ehash (fixed when entering this state)
        ehash_to_sat_ratio: f64,
        /// Total sats available (after mint fee)
        available_sats: u64,
        /// Total ehash to be redeemed (this keyset + bucketed orphans)
        total_ehash: u64,
        /// Minimum melt amount (sats)
        min_melt_sats: u64,
        /// When MELTING started
        entered_at: u64,
        /// Orphaned keysets sharing this payout
        bucketed_keysets: Vec<KeysetId>,
    },
    
    /// Redemption window closed. Unredeemed tokens forfeited.
    Expired {
        expired_at: u64,
        unredeemed_ehash: u64,
        unredeemed_sats: u64,
    },
}

/// What triggered keyset rotation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PayoutTrigger {
    BlockFound {
        block_hash: [u8; 32],
        prev_hash: [u8; 32],
        found_at_height: u64,
    },
    LnPayment {
        payment_hash: [u8; 32],
        amount_sats: u64,
    },
}
```

## Configuration

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeysetLifecycleConfig {
    /// Bitcoin consensus: 100 blocks for coinbase maturity
    pub coinbase_maturity_blocks: u64,  // default: 100
    
    /// How long users have to melt after keyset enters MELTING
    pub melting_duration_secs: u64,  // default: 1_209_600 (2 weeks)
    
    /// Minimum LN payment to trigger keyset rotation
    pub ln_liquidity_threshold_sats: u64,  // default: 1_000_000 (1M sats)
    
    /// Mint fee percentage (deducted before ratio calculation)
    pub mint_fee_percent: f64,  // default: 2.0
    
    /// Default minimum melt amount per keyset
    pub default_min_melt_sats: u64,  // default: 1000 (1k sats)
    
    /// How often to check for state transitions (seconds)
    pub state_check_interval_secs: u64,  // default: 60
}
```

## Payout Calculation

### Block Found Payout

```
1. Block found at height H
2. Wait for 100 confirmations (height H+100)
3. Query coinbase transaction value from bitcoin node
4. Calculate:
   - fee_sats = coinbase_sats * mint_fee_percent / 100
   - available_sats = coinbase_sats - fee_sats
   - total_ehash = keyset_ehash + sum(bucketed_orphan_ehash)
   - ehash_to_sat_ratio = available_sats / total_ehash
5. Transition to MELTING with fixed ratio
```

### LN Payment Payout

```
1. Inbound LN payment received (amount >= threshold)
2. Calculate immediately:
   - fee_sats = payment_sats * mint_fee_percent / 100
   - available_sats = payment_sats - fee_sats
   - total_ehash = keyset_ehash + sum(bucketed_orphan_ehash)
   - ehash_to_sat_ratio = available_sats / total_ehash
3. Transition to MELTING with fixed ratio
```

## Orphan Handling

### Detection

1. **Via Sv2 (immediate)**: Track expected `next_prev_hash`. If `ChainTipUpdate.prev_hash` doesn't match our block, potential orphan.

2. **Via Bitcoin RPC (verification)**: Query `getblock <our_block_hash>`. If not found or `confirmations < 0`, confirmed orphan.

### Bucketing

1. Orphaned keyset transitions: `Calculating → Orphaned`
2. Add to orphan bucket (pending keysets waiting for next block)
3. When next block reaches 100 confirmations:
   - Combine `total_ehash` from confirming keyset + all bucketed orphans
   - Calculate combined ratio
   - All keysets transition to MELTING together (same ratio)
   - Store `bucketed_keysets` list in MELTING state

### Chained Orphans

If a keyset in the orphan bucket has its associated block also orphaned:
1. Keep in bucket
2. Chain accumulates
3. All resolve together when a block finally confirms

## Melt Flow

### Quote Validation

1. Lookup keyset from proofs
2. Verify keyset is in `Melting` state
3. Check `remaining_sats >= requested_sats`
4. Calculate: `sat_amount = ehash_amount * keyset.ehash_to_sat_ratio`
5. Verify `sat_amount >= keyset.min_melt_sats`

### Execution

1. Verify and spend proofs (CDK handles)
2. Pay LN invoice via LDK
3. Decrement keyset's `available_sats`
4. Increment `redeemed_ehash`

## New Sv2 Message: ChainTipUpdate

```rust
#[derive(Debug, Clone)]
pub struct ChainTipUpdate {
    pub prev_hash: [u8; 32],
    pub height: u64,
}

impl ChainTipUpdate {
    pub const MSG_TYPE: u8 = 0x02;
}
```

Wire format (40 bytes):
```
+-------------------+--------+------------------------------------------+
| Field             | Bytes  | Description                              |
+-------------------+--------+------------------------------------------+
| prev_hash         | 32     | Previous block hash (new chain tip)      |
| height            | 8      | Current block height (little-endian u64) |
+-------------------+--------+------------------------------------------+
```

JDC forwards `SetNewPrevHash` messages from Template Provider as `ChainTipUpdate` to the mint.

## Database Schema

### New Tables (redb)

```rust
// Keyset lifecycle state
const KEYSET_STATE: TableDefinition<&[u8], &[u8]> = 
    TableDefinition::new("keyset_state");
// Key: keyset_id bytes
// Value: bincode-serialized KeysetLifecycle

// Ehash issued per keyset  
const KEYSET_ISSUED: TableDefinition<&[u8], u64> = 
    TableDefinition::new("keyset_issued");
// Key: keyset_id bytes
// Value: total ehash issued

// Chain tip history (for orphan detection)
const CHAIN_TIPS: TableDefinition<u64, &[u8]> = 
    TableDefinition::new("chain_tips");
// Key: height
// Value: prev_hash (32 bytes)

// Orphan bucket (keysets waiting to be bucketed)
const ORPHAN_BUCKET: TableDefinition<&[u8], &[u8]> = 
    TableDefinition::new("orphan_bucket");
// Key: keyset_id bytes
// Value: bincode-serialized OrphanInfo
```

## API Endpoints

### GET /v1/keysets/lifecycle

List all keysets with lifecycle state.

Response:
```json
[{
  "keyset_id": "00abc123...",
  "state": "Melting",
  "ehash_to_sat_ratio": 0.95,
  "available_sats": 1000000,
  "total_ehash": 1052631,
  "min_melt_sats": 1000,
  "entered_at": 1706000000,
  "expires_at": 1707209600,
  "bucketed_keysets": []
}]
```

### GET /v1/keysets/{id}/state

Detailed state for specific keyset.

### GET /v1/info/bolt12-offer

BOLT12 offer string for sending liquidity to the mint.

Response:
```json
{
  "offer": "lno1..."
}
```

## Implementation Phases

| Phase | Focus | Key Deliverable |
|-------|-------|-----------------|
| 1 | Core state machine | Types, transitions, storage |
| 2 | Block found trigger | Rotation on BlockFoundReport |
| 3 | Chain tip tracking | Sv2 ChainTipUpdate, confirmation counting |
| 4 | Orphan handling | Detection, bucketing, chaining |
| 5 | Ratio calculation | Bitcoin RPC, ehash:sat ratio |
| 6 | LN integration | LDK node, inbound payment trigger |
| 7 | Expiry | Time-limited MELTING, forfeiture |
| 8 | Melt flow | NUT-05, CLI commands |
| 9 | API | Keyset lifecycle endpoints |
| 10 | Testing | E2E tests in dev environment |

## Future Considerations (Deferred)

- **Ark integration**: Replace LN with Bark/VTXO payouts
- **Spilman channels**: Miner-funded one-way channels  
- **Dynamic pricing**: AMM or auction for ehash:sat rate
- **Market maker API**: External liquidity providers
- **Multi-pool support**: Different coinbase arrangements
