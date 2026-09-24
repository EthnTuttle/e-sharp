# ehash Sv2 Message Protocol

> **Note**: The authoritative version of this specification is now maintained in the [ehash-spec](../crates/ehash-spec/) crate and rendered as rustdoc. This file is kept for reference but may be outdated.

## Overview

ehash defines a set of Sv2 extension messages for communication between JDC (Job Declarator Client) and the ehash-mint daemon. These messages enable share reporting and chain tip tracking over an encrypted Noise channel.

## Protocol Design

- **Extension type**: `0x0100`
- **Transport**: Sv2 Noise protocol (NX handshake pattern)
- **Encoding**: Little-endian binary
- **Connection setup**: After the Noise handshake, the mint sends `MintConnectionSetup` to the JDC before any JDC→Mint messages flow. JDC→Mint messages are fire-and-forget (no ACK).

## Connection Sequence

```
JDC                              ehash-mint
 |                                    |
 |---- TCP connect -----------------> |
 |<--- Noise NX handshake ----------> |
 |<--- MintConnectionSetup (0x04) --- |   (mint sends coinbase scriptPubKey)
 |                                    |
 |--- ShareReport (0x00) -----------> |   (fire-and-forget)
 |--- BlockFoundReport (0x01) ------> |   (fire-and-forget, solo only)
 |--- RegisterChannelPubkey (0x02) -> |   (on miner authorize)
 |--- ChainTipUpdate (0x03) --------> |   (fire-and-forget, solo only)
```

## Message Types

| Type Code | Name | Direction | Size | Description |
|-----------|------|-----------|------|-------------|
| 0x00 | ShareReport | JDC → Mint | 73 bytes | Regular share submission |
| 0x01 | BlockFoundReport | JDC → Mint | 73 bytes | Share that found a block |
| 0x02 | RegisterChannelPubkey | JDC → Mint | 37 bytes | Associate hpub with a channel |
| 0x03 | ChainTipUpdate | JDC → Mint | 44 bytes | New chain tip notification |
| 0x04 | MintConnectionSetup | Mint → JDC | variable | Coinbase scriptPubKey for solo mining |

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
| height            | 8      | Absolute block height (little-endian u64)|
| n_bits            | 4      | Compact target of the tip (LE u32)       |
+-------------------+--------+------------------------------------------+
| Total             | 44     |                                          |
+-------------------+--------+------------------------------------------+
```

#### `height`

The **absolute** Bitcoin block height of the new tip, not a relative counter. JDC
derives it by decoding the BIP34 commitment from the leading bytes of the
template's coinbase scriptSig (`NewTemplate.coinbase_prefix`) and subtracting one:
the template's height is the block being mined, so the tip is one below it.

`0` is the sentinel for "could not derive a height" (`HEIGHT_UNKNOWN`; block 0 is
the genesis block, which no template will ever build on). The mint records such a
tip but drives no height-based logic from it, since confirmation counts and expiry
windows would both be meaningless.

#### `n_bits`

The compact target (nBits) of the new tip, taken verbatim from
`SetNewPrevHash.n_bits`. `0` means the sender did not supply one — it is not a
valid compact target, so it is unambiguous as a sentinel.

### Usage

The mint uses ChainTipUpdate for:

1. **Confirmation counting**: Track blocks since a block was found to determine coinbase maturity (100 blocks)
2. **Orphan detection**: Compare expected `prev_hash` against canonical chain via Bitcoin RPC
3. **Difficulty-epoch separation**: A change in `n_bits` on a 2016-block boundary is
   a retarget. The mint rotates every active keyset forward so that shares from
   different difficulty epochs never share a payout pool — a `difficulty_ratio` of
   1.0 represents different absolute work either side of a retarget. See
   [keyset-lifecycle.md](keyset-lifecycle.md).

The mint also polls its own Bitcoin RPC for the tip (`retarget_poll_interval_secs`),
so retarget detection still works when no JDC is connected or when the connected JDC
predates the `n_bits` field. The two sources are idempotent: a duplicate tip is
absorbed by the height upsert and the unchanged-nBits guard.

### Usage Note

**Solo mining only.** ChainTipUpdate is only sent in solo mining mode to track confirmations for coinbase maturity. In pool mining mode, keyset lifecycle is triggered by LN/on-chain payments instead, so confirmation counting is not needed.

The JDC sends this message when receiving `SetNewPrevHash` from the Template Provider and `JdMode::SoloMining` is active.

## MintConnectionSetup (0x04)

Sent by the mint to the JDC immediately after the Noise NX handshake completes. This message provides the LDK wallet's `scriptPubKey` that the JDC must use as the coinbase output for solo-mining block templates.

### Wire Format

```
+-------------------+--------+------------------------------------------+
| Field             | Bytes  | Description                              |
+-------------------+--------+------------------------------------------+
| coinbase_script   | 1+N    | Length-prefixed script bytes (B0255)     |
+-------------------+--------+------------------------------------------+
```

The `coinbase_script` field uses the Sv2 `B0255` encoding: a 1-byte length prefix followed by up to 255 bytes of script data.

Typical sizes:
- P2WPKH: 22 bytes script (1 byte prefix + 22 bytes data = 23 bytes on wire)
- P2TR: 34 bytes script (1 byte prefix + 34 bytes data = 35 bytes on wire)

### Field Details

- **coinbase_script**: The `scriptPubKey` of the mint's LDK on-chain wallet address. Generated fresh from the LDK node via `onchain_payment().new_address()` on each connection. The JDC uses this to construct the coinbase transaction output in solo mining mode.

### Semantics

1. The mint sends this message exactly once per connection, immediately after the handshake.
2. The JDC reads this message with a 10-second timeout. If the timeout expires or the message is malformed, the JDC treats the connection as failed and retries.
3. After reading, the JDC drops the read half of the connection and proceeds to the write-only share reporting loop.
4. The JDC startup process waits up to 60 seconds for the first successful `MintConnectionSetup` before building coinbase outputs. If no script is received in time, startup fails.

### Usage Note

**Solo mining only.** The coinbase output is only relevant in solo mining mode, where the JDC directly constructs block templates. In pool mining mode, the Pool sets the coinbase and this script is unused.

The static `coinbase_reward_script` config field is removed from the JDC configuration when `ehash_mint` is enabled. The mint is the sole authority for the coinbase address.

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
