# ehash Sv2 Message Protocol

## Overview

ehash defines a set of Sv2 extension messages for communication between JDC (Job Declarator Client) and the ehash-mint daemon. These messages enable share reporting and chain tip tracking over an encrypted Noise channel.

## Protocol Design

- **Fire-and-forget**: JDC sends messages, mint processes them, no acknowledgment or error response
- **Extension type**: `0x0100`
- **Transport**: Sv2 Noise protocol (NX handshake pattern)
- **Encoding**: Little-endian binary

## Message Types

| Type Code | Name | Size | Description |
|-----------|------|------|-------------|
| 0x00 | ShareReport | 73 bytes | Regular share submission |
| 0x01 | BlockFoundReport | 73 bytes | Share that found a block |
| 0x02 | RegisterChannelPubkey | 37 bytes | Associate hpub with a channel |
| 0x03 | ChainTipUpdate | 40 bytes | New chain tip notification |

## ShareReport (0x00)

Sent by JDC when a miner submits a valid share.

### Wire Format

```
+-------------------+--------+------------------------------------------+
| Field             | Bytes  | Description                              |
+-------------------+--------+------------------------------------------+
| pubkey            | 33     | Miner's compressed secp256k1 pubkey      |
| share_hash        | 32     | SHA256d hash of the share (deduplication)|
| difficulty_ratio  | 8      | share_difficulty / network_difficulty    |
+-------------------+--------+------------------------------------------+
| Total             | 73     |                                          |
+-------------------+--------+------------------------------------------+
```

### Field Details

- **pubkey**: 33-byte compressed secp256k1 public key extracted from the miner's `user_identity` field (bech32 "hpub" format)
- **share_hash**: Double SHA256 hash of the share, used for deduplication at the mint
- **difficulty_ratio**: Pre-computed by JDC as `channel_target.difficulty() / network_target.difficulty()`, expressed as f64 (IEEE 754 double precision)

## BlockFoundReport (0x01)

Sent by JDC when a miner submits a share that meets the network difficulty target.

### Wire Format

Identical to ShareReport:

```
+-------------------+--------+------------------------------------------+
| Field             | Bytes  | Description                              |
+-------------------+--------+------------------------------------------+
| pubkey            | 33     | Miner's compressed secp256k1 pubkey      |
| share_hash        | 32     | SHA256d hash of the share (deduplication)|
| difficulty_ratio  | 8      | share_difficulty / network_difficulty    |
+-------------------+--------+------------------------------------------+
| Total             | 73     |                                          |
+-------------------+--------+------------------------------------------+
```

### Semantics

The message type (0x01 vs 0x00) encodes the block-found status rather than a separate field. This saves one byte and provides cleaner semantics. When the mint receives a BlockFoundReport, it:

1. Creates a quote with the block bonus multiplier applied
2. Triggers keyset rotation (ACTIVE -> CALCULATING)
3. Records the block for confirmation tracking

### Usage Note

**Solo mining only.** JDC only sends BlockFoundReport when operating in solo mining mode (no upstream Pool connection). In pool mining mode, the Pool receives the coinbase reward, not the JDC, so BlockFoundReport should not be sent.

The JDC detects its operating mode and conditionally sends this message only when `JdMode::SoloMining` is active.

## RegisterChannelPubkey (0x02)

Sent from the translator to JDC after `mining.authorize` is received, to associate the miner's hpub with their already-opened channel for ehash token issuance.

This message solves the timing problem where the channel must be opened before the miner's authorize message is received (to provide extranonce in the subscribe response), but the hpub is only known after authorize.

### Wire Format

```
+------------+--------+--------------------------------+
| Field      | Bytes  | Description                    |
+------------+--------+--------------------------------+
| channel_id | 4      | Channel ID (little-endian u32) |
| pubkey     | 33     | Compressed secp256k1 pubkey    |
+------------+--------+--------------------------------+
| Total      | 37     |                                |
+------------+--------+--------------------------------+
```

### Field Details

- **channel_id**: The channel ID assigned during `OpenStandardMiningChannel.Success`. Little-endian u32.
- **pubkey**: 33-byte compressed secp256k1 public key parsed from the miner's `mining.authorize` user identity (bech32 "hpub" format).

### Timing

JDC must receive this message within 5 seconds of channel open. If the timeout is exceeded, the downstream miner is disconnected. Shares received on the channel before this message arrives are buffered and processed once the pubkey is registered.

### Usage Note

Sent in both pool mining and solo mining modes. Unlike BlockFoundReport and ChainTipUpdate, this message is required whenever a miner connects, regardless of operating mode.

## ChainTipUpdate (0x03)

Sent by JDC when it receives a `SetNewPrevHash` message from the Template Provider, indicating a new best block.

### Wire Format

```
+-------------------+--------+------------------------------------------+
| Field             | Bytes  | Description                              |
+-------------------+--------+------------------------------------------+
| prev_hash         | 32     | Previous block hash (new chain tip)      |
| height            | 8      | Current block height (little-endian u64) |
+-------------------+--------+------------------------------------------+
| Total             | 40     |                                          |
+-------------------+--------+------------------------------------------+
```

### Usage

The mint uses ChainTipUpdate for:

1. **Confirmation counting**: Track blocks since a block was found to determine coinbase maturity (100 blocks)
2. **Orphan detection**: Compare expected `prev_hash` against canonical chain via Bitcoin RPC

### Usage Note

**Solo mining only.** ChainTipUpdate is only sent in solo mining mode to track confirmations for coinbase maturity. In pool mining mode, keyset lifecycle is triggered by LN/on-chain payments instead, so confirmation counting is not needed.

The JDC sends this message when receiving `SetNewPrevHash` from the Template Provider and `JdMode::SoloMining` is active.

## Amount Calculation

When processing ShareReport or BlockFoundReport, the mint calculates the token amount:

```
amount = difficulty_ratio * base_reward * multiplier
```

Where:
- `difficulty_ratio`: From the message (pre-computed by JDC)
- `base_reward`: Configurable mint parameter
- `multiplier`: `block_bonus_multiplier` for BlockFoundReport, otherwise 1

Minimum amount is always 1 ehash per valid share.

## Design Rationale

### Pre-computed difficulty_ratio

The JDC pre-computes `share_difficulty / network_difficulty` rather than sending both values separately. This:
- Avoids large integer representation issues with network difficulty
- Reduces message size
- Simplifies mint-side calculation

### No timestamp/sequence/channel_id

These fields were considered but omitted:
- **Timestamp**: The mint uses its own receive time; JDC-side timestamps add complexity without benefit
- **Sequence number**: Fire-and-forget design doesn't need ordering guarantees
- **Channel ID**: The pubkey uniquely identifies the miner; internal JDC channel mappings aren't needed by the mint

### Block status in message type

Using separate message types (0x00 vs 0x01) for regular shares vs block-finding shares:
- Saves 1 byte per message vs a boolean field
- Provides cleaner type-level distinction
- Allows different processing paths without field inspection
