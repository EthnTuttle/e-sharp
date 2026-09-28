# Sv2 Protocol

The ehash Sv2 wire protocol defines five extension messages for communication
between JDC (Job Declarator Client) and the ehash-mint daemon. These messages
enable share reporting, miner registration, chain tip tracking, and connection
setup over an encrypted Noise channel.

## Protocol Overview

| Property | Value |
|----------|-------|
| Extension type | `0x0100` (256) |
| Transport | Sv2 Noise protocol (NX handshake pattern) |
| Encoding | Little-endian binary |
| Channel bit | `false` (all messages are connection-level) |
| Semantics | Fire-and-forget (JDC to Mint direction has no ACK) |
| Participants | JDC (sender) and ehash-mint (receiver) |

The protocol uses Sv2 extension framing. Each message carries the standard Sv2
header (6 bytes: extension\_type u16, msg\_type u8, msg\_length u24) followed by
the payload. The Noise NX handshake authenticates the mint to the JDC without
requiring JDC credentials.

## Connection Sequence

```
JDC                                    ehash-mint
 |                                          |
 |-------- TCP connect -------------------> |
 |<======= Noise NX handshake ============> |
 |                                          |
 |<--- MintConnectionSetup (0x04) -------- |  (coinbase scriptPubKey)
 |                                          |
 |--- RegisterChannelPubkey (0x02) ------> |  (on miner authorize)
 |--- ShareReport (0x00) ----------------> |  (fire-and-forget)
 |--- ShareReport (0x00) ----------------> |  (fire-and-forget)
 |--- BlockFoundReport (0x01) -----------> |  (solo mode only)
 |--- ChainTipUpdate (0x03) -------------> |  (solo mode only)
 |                                          |
```

After the Noise handshake completes, the mint sends a single
`MintConnectionSetup` message. The JDC reads it with a 10-second timeout, then
drops the read half of the connection. All subsequent communication is
unidirectional: JDC writes, mint reads. No acknowledgments or error responses
are defined.

## Message Catalog

| Type | Name | Direction | Size (bytes) | Description |
|------|------|-----------|--------------|-------------|
| `0x00` | ShareReport | JDC -> Mint | 73 | Regular share submission |
| `0x01` | BlockFoundReport | JDC -> Mint | 73 | Share that found a block (solo only) |
| `0x02` | RegisterChannelPubkey | JDC -> Mint | 37 | Associate hpub with a channel |
| `0x03` | ChainTipUpdate | JDC -> Mint | 44 | New chain tip notification (solo only) |
| `0x04` | MintConnectionSetup | Mint -> JDC | 1+N (variable) | Coinbase scriptPubKey for solo mining |

## ShareReport (0x00)

Sent by JDC when a miner submits a valid share. The mint creates a pre-paid
ecash quote for the miner identified by `pubkey`.

### Wire Format

| Offset | Field | Size | Type | Description |
|--------|-------|------|------|-------------|
| 0 | `pubkey` | 33 | `CompressedPubKey` | Miner's compressed secp256k1 public key |
| 33 | `share_hash` | 32 | `U256` | SHA256d hash of the share |
| 65 | `difficulty_ratio` | 8 | `u64` (f64 bits) | share\_difficulty / network\_difficulty |
| **Total** | | **73** | | |

### Field Semantics

- **pubkey** -- The 33-byte compressed secp256k1 public key extracted from the
  miner's `user_identity` field. Encoded in bech32 "hpub" format at the Sv1
  layer but transmitted as raw bytes on the wire.

- **share_hash** -- Double SHA256 hash of the share header. Used by the mint
  for deduplication. Stored in internal byte order (little-endian U256).

- **difficulty_ratio** -- Pre-computed by the JDC as:

  ```
  channel_target.difficulty() / network_target.difficulty()
  ```

  Stored as the raw bit pattern of an IEEE 754 double-precision float (`f64`).
  The JDC transmits `ratio.to_bits()` and the mint recovers with
  `f64::from_bits(wire_value)`. This avoids floating-point portability issues
  since the bit pattern is transferred exactly.

## BlockFoundReport (0x01)

Sent by JDC when a miner submits a share that meets or exceeds the network
difficulty target. The message type alone distinguishes this from a regular
share -- no additional fields are needed.

### Wire Format

| Offset | Field | Size | Type | Description |
|--------|-------|------|------|-------------|
| 0 | `pubkey` | 33 | `CompressedPubKey` | Miner's compressed secp256k1 public key |
| 33 | `share_hash` | 32 | `U256` | SHA256d hash of the block header |
| 65 | `difficulty_ratio` | 8 | `u64` (f64 bits) | share\_difficulty / network\_difficulty |
| **Total** | | **73** | | |

Identical layout to ShareReport. The `difficulty_ratio` will be >= 1.0 since
the share met network difficulty.

### Semantics

When the mint receives a BlockFoundReport it:

1. Creates a quote with the `block_bonus_multiplier` applied
2. Triggers keyset rotation (ACTIVE -> CALCULATING)
3. Records the block hash for confirmation tracking via ChainTipUpdate

### Mode Constraint

**Solo mining only.** The JDC sends BlockFoundReport only when operating in
solo mining mode (`JdMode::SoloMining`). In pool mining mode the pool receives
the coinbase reward, so block-found events are irrelevant to the mint.

## RegisterChannelPubkey (0x02)

Sent from the translator to the JDC after `mining.authorize` is received. This
associates the miner's hpub with their already-opened mining channel for ehash
token issuance.

### Wire Format

| Offset | Field | Size | Type | Description |
|--------|-------|------|------|-------------|
| 0 | `channel_id` | 4 | `u32` | Channel ID (little-endian) |
| 4 | `pubkey` | 33 | `CompressedPubKey` | Miner's compressed secp256k1 public key |
| **Total** | | **37** | | |

### Field Semantics

- **channel_id** -- The channel ID assigned during
  `OpenStandardMiningChannel.Success`. The JDC uses this to look up the
  downstream connection and associate subsequent shares with the pubkey.

- **pubkey** -- 33-byte compressed secp256k1 public key parsed from the
  miner's `mining.authorize` user identity string (bech32 "hpub" format).

### Timing Constraint

The JDC must receive this message within **5 seconds** of the channel open. If
the timeout is exceeded, the downstream miner is disconnected to prevent
unattributed shares from accumulating.

### Share Buffering

Shares received on the channel before `RegisterChannelPubkey` arrives are
buffered in memory. Once the pubkey is registered, all buffered shares are
processed and forwarded to the mint with the correct pubkey attached.

### Mode Constraint

**Both modes.** Unlike BlockFoundReport and ChainTipUpdate, this message is
required whenever a miner connects, regardless of operating mode (pool or solo).

## ChainTipUpdate (0x03)

Sent by JDC when it receives a `SetNewPrevHash` message from the Template
Provider, indicating a new best block on the Bitcoin network.

### Wire Format

| Offset | Field | Size | Type | Description |
|--------|-------|------|------|-------------|
| 0 | `prev_hash` | 32 | `U256` | Block hash of the new chain tip |
| 32 | `height` | 8 | `u64` | Absolute block height (little-endian) |
| 40 | `n_bits` | 4 | `u32` | Compact target of the tip (little-endian) |
| **Total** | | **44** | | |

### Field Semantics

- **prev_hash** -- The hash of the block that is now the chain tip. Stored in
  internal byte order (little-endian U256). The mint compares this against the
  expected next-block parent to detect reorgs.

- **height** -- The **absolute** Bitcoin height of the new chain tip, used for
  confirmation counting (coinbase maturity requires 100 confirmations) and for
  the melting-expiry window.

  JDC derives it by decoding the BIP34 commitment from the leading bytes of the
  template's coinbase scriptSig (`NewTemplate.coinbase_prefix`), then subtracting
  one: the template's height is the block being *mined*, so the tip is one below.

  `0` (`HEIGHT_UNKNOWN`) means the height could not be derived — unambiguous,
  since no template builds on the genesis block. The mint records the tip but
  drives no height-based logic from it.

  Earlier builds sent a local counter starting at 0 here. The mint rejects a
  forward height jump larger than 2016 blocks rather than mixing height spaces:
  adopting a real mainnet height while carrying counter-space tips would make
  every melting keyset appear expired and forfeit user tokens. Clear
  `ehash_chain_tips` to adopt a new height space deliberately.

- **n_bits** -- The compact target of the new tip, verbatim from
  `SetNewPrevHash.n_bits`. `0` means the sender supplied none (not a valid
  compact target, so it works as a sentinel).

### Usage

The mint uses ChainTipUpdate for:

1. **Confirmation counting** -- Track blocks since a block was found to
   determine when the coinbase output matures (100 blocks). Triggers keyset
   transition from CALCULATING to REDEEMABLE.

2. **Orphan detection** -- If the `prev_hash` does not match the expected
   parent (the previously found block hash or its descendant), a reorg has
   occurred. The mint cross-references with Bitcoin RPC to confirm orphan
   status and applies orphan bucketing to affected keysets.

3. **Difficulty-epoch separation** -- A change in `n_bits` on a 2016-block
   boundary is a retarget. The mint rotates every active keyset forward and
   buckets the old one, so shares from different difficulty epochs never share a
   payout pool. This matters because `difficulty_ratio` is relative: a ratio of
   1.0 represents different absolute work either side of a retarget. See
   [keyset-lifecycle.md](keyset-lifecycle.md).

### Mode Constraint

**Solo mining only.** ChainTipUpdate is only sent when `JdMode::SoloMining` is
active. In pool mining mode, keyset lifecycle is driven by LN/on-chain payments
rather than coinbase confirmation tracking.

The mint therefore does not depend on this message for retarget detection: it
also polls its own Bitcoin RPC for the tip every
`keyset.retarget_poll_interval_secs`. The two sources are idempotent — a
duplicate tip is absorbed by the height upsert and the unchanged-nBits guard —
so epoch separation holds in pool mode, with no JDC connected, and against a JDC
build that predates the `n_bits` field.

## MintConnectionSetup (0x04)

Sent by the mint to the JDC immediately after the Noise NX handshake
completes. This is the **only** Mint-to-JDC message in the protocol.

### Wire Format

| Offset | Field | Size | Type | Description |
|--------|-------|------|------|-------------|
| 0 | `coinbase_script` | 1+N | `B0255` | Length-prefixed scriptPubKey bytes |
| **Total** | | **1+N** | | |

The `coinbase_script` field uses the Sv2 `B0255` encoding: a single byte
length prefix (0..255) followed by that many bytes of script data.

Typical on-wire sizes:

| Script Type | Script Length | Wire Size (1 + N) |
|-------------|-------------|-------------------|
| P2WPKH | 22 bytes | 23 bytes |
| P2TR | 34 bytes | 35 bytes |

### Field Semantics

- **coinbase_script** -- The `scriptPubKey` of the mint's LDK on-chain wallet.
  Generated fresh via `onchain_payment().new_address()` on each new connection.
  The JDC inserts this as the coinbase transaction output when constructing
  solo-mining block templates.

### Connection Lifecycle

1. The mint sends `MintConnectionSetup` exactly **once** per connection,
   immediately after the Noise handshake completes.

2. The JDC reads this message with a **10-second timeout**. If the timeout
   expires or the message is malformed, the JDC treats the connection as failed
   and retries with exponential backoff.

3. After reading, the JDC drops the read half of the TCP connection and enters
   a write-only share reporting loop.

4. On startup, the JDC waits up to **60 seconds** for the first successful
   `MintConnectionSetup` before constructing coinbase outputs. If no script is
   received in time, the JDC startup fails.

### Mode Constraint

**Solo mining only.** The coinbase scriptPubKey is only relevant in solo mining
mode where the JDC directly constructs block templates. In pool mining mode,
the pool sets the coinbase output. The JDC's static `coinbase_reward_script`
config field is removed when `ehash_mint` is enabled -- the mint is the sole
authority for the coinbase address.

## Amount Calculation

When processing a ShareReport or BlockFoundReport, the mint looks up the
difficulty tranche whose `[floor, ceiling)` band contains the ratio and
calculates the ecash token amount in that tranche's unit (`ehash-t{i}`):

```
normalized = clamp((difficulty_ratio - floor) / (ceiling - floor), 0, 1)
amount     = normalized * base_reward * multiplier
```

Where:

| Variable | Source | Description |
|----------|--------|-------------|
| `difficulty_ratio` | Wire message | Pre-computed by JDC |
| `floor`, `ceiling`, `base_reward` | Mint `[[tranches]]` config | The share's tranche band and its maximum ehash per share |
| `multiplier` | Message type | `block_bonus_multiplier` for BlockFoundReport, 1 for ShareReport |

A minimum of **1 ehash** is issued per share inside a band. Shares below the
lowest floor are aggregated until they add up to a tranche-0 entry. See
[token-economics.md](token-economics.md).

### Example

With the default tranches, a share at difficulty 0.05 of network difficulty
lands halfway through tranche 2 (Silver, floor 1e-4, ceiling 1e-1,
base_reward 25):

```
normalized = (0.05 - 0.0001) / (0.1 - 0.0001) = 0.4995
amount     = 0.4995 * 25 * 1 = 12 ehash-t2
```

## Design Rationale

### Pre-computed difficulty\_ratio

The JDC pre-computes `share_difficulty / network_difficulty` rather than sending
both values separately. This design choice:

- **Avoids bigint representation** -- Network difficulty can exceed 2^64 on
  mainnet. Transmitting it would require 32-byte integers on both sides.
  A single f64 ratio captures the relationship with sufficient precision.

- **Reduces message size** -- One 8-byte field instead of two 32-byte fields
  saves 56 bytes per share report.

- **Simplifies mint logic** -- The mint multiplies a single float by its config
  values rather than performing large integer division.

### No timestamp, sequence number, or channel\_id

These fields were considered and intentionally omitted:

| Omitted Field | Reason |
|---------------|--------|
| Timestamp | Mint uses its own receive time. JDC-side timestamps add complexity without benefit for the fire-and-forget model. |
| Sequence number | No ordering guarantees needed. The mint processes shares independently. Deduplication uses `share_hash`. |
| Channel ID | The `pubkey` uniquely identifies the miner. Internal JDC channel mappings are irrelevant to the mint. |

### Block status encoded in message type

Using separate message types (`0x00` vs `0x01`) rather than a boolean field:

- Saves 1 byte per message (no `is_block_found: bool` field)
- Provides type-level distinction enabling different processing paths without
  field inspection
- Aligns with Sv2 convention of using message types to distinguish semantics

## Solo vs Pool Mode

The JDC operates in one of two modes, which determines which messages are sent:

| Message | Pool Mode | Solo Mode |
|---------|-----------|-----------|
| MintConnectionSetup (0x04) | Received (script unused) | Received (script used for coinbase) |
| RegisterChannelPubkey (0x02) | Sent | Sent |
| ShareReport (0x00) | Sent | Sent |
| BlockFoundReport (0x01) | **Never sent** | Sent when share meets network target |
| ChainTipUpdate (0x03) | **Never sent** | Sent on each new block |

### Mode Switching

The JDC determines its mode based on Pool connectivity:

- **Pool reachable** -- Pool mining mode. JDC connects upstream to the pool,
  relays shares, and only sends ShareReport + RegisterChannelPubkey to the mint.

- **Pool unreachable** -- Solo mining mode (fallback). JDC connects to the
  Template Provider directly, constructs blocks using the mint's coinbase
  script, and sends the full message set including BlockFoundReport and
  ChainTipUpdate.

Mode transitions happen automatically. When the pool becomes reachable again,
the JDC reconnects and stops sending solo-mode messages. The mint handles both
message subsets transparently -- it simply ignores the absence of solo-mode
messages when in pool mode.
