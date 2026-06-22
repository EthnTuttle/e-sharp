---
title: "Spec: ehash Protocol"
type: spec
format: spec
sources:
  - wiki/concepts/share-tokenization-landscape.md
  - wiki/concepts/tranche-difficulty-band-calibration.md
  - wiki/concepts/mining-pool-payout-scheme-mathematics.md
  - wiki/concepts/ecash-mint-dos-threat-model.md
  - wiki/concepts/cashu-nut-compliance-checklist.md
  - wiki/topics/ehash-deployment-playbook.md
  - wiki/topics/ehash-lnurl-payment-receiving.md
  - wiki/topics/lightning-service-providers.md
generated: 2026-06-21
---

# ehash Protocol Specification

> Generated from [e-sharp local wiki](.wiki/) (55 articles consulted, derived from code at `/home/ethan/code/e-sharp`)

## Executive Summary

ehash is a protocol for issuing Cashu ecash tokens as bearer representations of Bitcoin mining shares submitted via Stratum V2. Miners receive blind-signed tokens proportional to their proof-of-work contribution, redeemable for satoshis when payout events occur. The system provides cryptographic payment privacy (unlinkable token redemption), eliminates minimum withdrawal thresholds, and requires no user accounts.

The protocol composes three existing systems — Stratum V2 (share transport), Cashu (blind ecash), and LDK (Lightning settlement) — into a unified pipeline: share submission → token issuance → keyset lifecycle → Lightning melt.

---

## 1. System Architecture

```text
┌─────────┐    SV1     ┌────────────┐   SV2    ┌─────────┐    SV2    ┌──────┐
│  Miner  │ ────────── │ Translator │ ──────── │   JDC   │ ──────── │ Pool │
│ (ASIC)  │            │ (SV1→SV2)  │          │         │          │      │
└─────────┘            └────────────┘          └────┬────┘          └──────┘
                                                    │
                                          Sv2 Noise │ ext 0x0100
                                                    │
                                                    ▼
                                            ┌───────────────┐
                                            │  ehash-mint   │
                                            │               │
                                            │ ┌───────────┐ │       ┌──────────────┐
                                            │ │Sv2Listener│ │       │  ehash-cli   │
                                            │ └─────┬─────┘ │       │  (wallet)    │
                                            │       ▼       │       └──────┬───────┘
                                            │ ┌───────────┐ │              │
                                            │ │  Quote    │ │              │
                                            │ │  Manager  │ │              │ HTTP/Cashu NUT
                                            │ └─────┬─────┘ │              │
                                            │       ▼       │              ▼
                                            │ ┌───────────┐ │◀───── ┌───────────┐
                                            │ │  CDK Mint │ │       │ HTTP API  │
                                            │ └─────┬─────┘ │       └───────────┘
                                            │       ▼       │
                                            │ ┌───────────┐ │       ┌──────────────┐
                                            │ │  Keyset   │ │       │  ehash-forge │
                                            │ │ Lifecycle │ │       │  (GUI)       │
                                            │ └─────┬─────┘ │       └──────┬───────┘
                                            │       ▼       │              │
                                            │ ┌───────────┐ │              │ Iroh P2P
                                            │ │ LDK Node  │ │◀─────────────┘
                                            │ └───────────┘ │
                                            │               │       ┌──────────────┐
                                            │ ┌───────────┐ │       │    Mobile    │
                                            │ │ Iroh RPC  │ │◀──────│    Client    │
                                            │ └───────────┘ │       └──────────────┘
                                            └───────────────┘
```

### 1.1 Component Map

| Component | Crate | Role |
|-----------|-------|------|
| ehash-core | `crates/ehash-core` | Identity types: `EhashPubkey`, bech32m "hpub" encoding, SV2 TLV extension |
| ehash-sv2 | `crates/ehash-sv2` | Wire protocol: 5 message types over Sv2 extension channel |
| ehash-mint | `crates/ehash-mint` | Mint daemon: Sv2 listener, CDK integration, keyset lifecycle, LDK node, HTTP API |
| ehash-cli | `crates/ehash-cli` | CLI wallet: NUT-28 quote discovery, minting, melting, send/receive |
| ehash-forge | `crates/ehash-forge` | Desktop GUI wallet (egui): balance, minting, melting, translator monitoring |
| ehash-iroh | `crates/ehash-iroh` | P2P connectivity layer: Iroh QUIC transport, RPC services, admission control |
| ehash-mobile-core | `crates/ehash-mobile-core` | Mobile client library: pairing, balance queries, auto-melt |
| ehash-mobile-protocol | `crates/ehash-mobile-protocol` | Wire protocol types for mobile↔daemon communication |
| ehash-dev | `crates/ehash-dev` | Development environment orchestrator (regtest stack) |
| ehash-tests | `crates/ehash-tests` | End-to-end test harness (22 test scenarios) |
| ehash-spec | `crates/ehash-spec` | Formal specification documents (rustdoc-rendered) |
| portalloc | `crates/portalloc` | Dynamic port allocation for multi-slot testing |
| refiner-fire | `crates/refiner-fire` | Shared egui widgets for token/keyset visualization |

### 1.2 External Dependencies

| System | Version | Purpose |
|--------|---------|---------|
| Stratum V2 | PioneerHash fork of `stratum-mining/stratum` | Binary protocol, Noise transport, Sv2 framing |
| CDK (Cashu Dev Kit) | PioneerHash fork | Blind signatures, mint operations, NUT compliance |
| LDK Node | `ldk-node` crate | Embedded Lightning node for melt payouts |
| Iroh | 1.0.0 stable | NAT-traversing P2P QUIC transport |
| Bitcoin Core | multiprocess IPC build | Template provider (solo mode), RPC (orphan detection) |

### 1.3 Operational Modes

| Mode | Pool Connection | Payout Trigger | Messages to Mint |
|------|----------------|----------------|------------------|
| **Pool mining** | Connected to upstream SV2 pool | Inbound LN payment ≥ threshold | ShareReport, RegisterChannelPubkey |
| **Solo mining** | Direct to template provider | Block found (100-block maturity) | ShareReport, BlockFoundReport, ChainTipUpdate, RegisterChannelPubkey |
| **Fallback** | Auto-switch on pool disconnect | Solo triggers while disconnected | Full message set |

---

## 2. Identity System

### 2.1 EhashPubkey

A 33-byte compressed secp256k1 public key serving as the miner's pseudonymous identity.

| Byte Offset | Length | Description |
|-------------|--------|-------------|
| 0 | 1 | Prefix: `0x02` (even y) or `0x03` (odd y) |
| 1..33 | 32 | x-coordinate on secp256k1 |

**Validation**: Prefix must be `0x02` or `0x03`. Any other value (e.g., `0x04` uncompressed) is rejected.

### 2.2 Bech32m Encoding ("hpub")

| Property | Value |
|----------|-------|
| HRP | `hpub` |
| Separator | `1` |
| Variant | Bech32m (BIP-350) |
| Data | 33 bytes (compressed secp256k1) |

Example: `hpub1q0886en7lnhwa2c2dqx99eeapvzqepdlmjxhj3e9nreuzctw9lqcc57mf0`

Case-insensitive. Decoding validates HRP, length (33 bytes), and prefix byte.

### 2.3 Username Format

Miners communicate identity via the SV1 `mining.authorize` user_identity field:

| Format | Example | Description |
|--------|---------|-------------|
| Bare hpub | `hpub1q08...c57mf0` | Entire username is the pubkey |
| With worker suffix | `hpub1q08...c57mf0.worker1` | Pubkey + `.` + worker name |
| Multi-part suffix | `hpub1q08...c57mf0.rig1.gpu0` | First `.` separates pubkey from suffix |

Worker suffixes are informational only and not used for token accounting.

### 2.4 SV2 TLV Extension

| Constant | Value | Description |
|----------|-------|-------------|
| `EXTENSION_TYPE_EHASH` | `0x0003` | Extension type identifier |
| `TLV_FIELD_TYPE_EHASH_PUBKEY` | `0x01` | Field type within extension |
| `EHASH_PUBKEY_LENGTH` | `33` | Fixed payload length |

Wire format (38 bytes total):

```
┌───────────────────┬────────────┬───────────┬──────────────────────┐
│ extension_type    │ field_type │ length    │ value                │
│ 0x03 0x00 (2B LE)│ 0x01 (1B)  │ 0x21 0x00 │ <33-byte pubkey>     │
└───────────────────┴────────────┴───────────┴──────────────────────┘
```

---

## 3. Sv2 Wire Protocol

### 3.1 Protocol Properties

| Property | Value |
|----------|-------|
| Extension type | `0x0100` (256) |
| Transport | Sv2 Noise protocol (NX handshake pattern) |
| Encoding | Little-endian binary |
| Channel bit | `false` (connection-level messages) |
| Semantics | Fire-and-forget (JDC→Mint has no ACK) |

### 3.2 Connection Sequence

```
JDC                                    ehash-mint
 |                                          |
 |-------- TCP connect -------------------> |
 |<======= Noise NX handshake ============> |
 |                                          |
 |<--- MintConnectionSetup (0x04) -------- |   (coinbase scriptPubKey)
 |                                          |
 |--- RegisterChannelPubkey (0x02) ------> |   (on miner authorize)
 |--- ShareReport (0x00) ----------------> |   (fire-and-forget)
 |--- BlockFoundReport (0x01) -----------> |   (solo mode only)
 |--- ChainTipUpdate (0x03) -------------> |   (solo mode only)
```

After the Noise handshake, the mint sends `MintConnectionSetup` once. The JDC reads it (10s timeout), drops the read half, and enters write-only mode.

### 3.3 Message Catalog

| Type | Name | Direction | Size | Mode |
|------|------|-----------|------|------|
| `0x00` | ShareReport | JDC → Mint | 73 B | Both |
| `0x01` | BlockFoundReport | JDC → Mint | 73 B | Solo only |
| `0x02` | RegisterChannelPubkey | JDC → Mint | 37 B | Both |
| `0x03` | ChainTipUpdate | JDC → Mint | 40 B | Solo only |
| `0x04` | MintConnectionSetup | Mint → JDC | 1+N B | Both (solo uses it) |

### 3.4 ShareReport (0x00)

| Offset | Field | Size | Type | Description |
|--------|-------|------|------|-------------|
| 0 | pubkey | 33 | CompressedPubKey | Miner's compressed secp256k1 pubkey |
| 33 | share_hash | 32 | U256 | SHA256d of the share (deduplication) |
| 65 | difficulty_ratio | 8 | u64 (f64 bits) | share_difficulty / network_difficulty |

`difficulty_ratio` is stored as raw IEEE 754 f64 bit pattern (`ratio.to_bits()` on send, `f64::from_bits(wire_value)` on receive).

### 3.5 BlockFoundReport (0x01)

Identical wire layout to ShareReport. Message type distinguishes semantics. `difficulty_ratio` will be ≥ 1.0.

On receipt, the mint:
1. Creates quote with `block_bonus_multiplier` applied
2. Triggers keyset rotation (ACTIVE → CALCULATING)
3. Records block hash for confirmation tracking

### 3.6 RegisterChannelPubkey (0x02)

| Offset | Field | Size | Type | Description |
|--------|-------|------|------|-------------|
| 0 | channel_id | 4 | u32 (LE) | Channel ID from OpenStandardMiningChannel.Success |
| 4 | pubkey | 33 | CompressedPubKey | Miner's compressed secp256k1 pubkey |

**Timing constraint**: Must arrive within 5 seconds of channel open. Shares before registration are buffered; timeout disconnects the miner.

### 3.7 ChainTipUpdate (0x03)

| Offset | Field | Size | Type | Description |
|--------|-------|------|------|-------------|
| 0 | prev_hash | 32 | U256 | Block hash of new chain tip |
| 32 | height | 8 | u64 (LE) | Block height |

Used for confirmation counting (coinbase maturity) and orphan detection (prev_hash mismatch).

### 3.8 MintConnectionSetup (0x04)

| Offset | Field | Size | Type | Description |
|--------|-------|------|------|-------------|
| 0 | coinbase_script | 1+N | B0255 | Length-prefixed scriptPubKey |

Typical sizes: P2WPKH = 23 bytes on wire, P2TR = 35 bytes on wire. Generated fresh per connection via LDK `onchain_payment().new_address()`.

---

## 4. Token Economics

### 4.1 ehash as Currency Unit

ehash is a custom `CurrencyUnit` within CDK. It is NOT bitcoin-denominated. One ehash represents a unit of proof-of-work contribution. Tokens are only convertible to satoshis during a keyset's Melting window at a fixed ratio.

Token denominations: powers of 2 from 2^0 (1) to 2^31 (2,147,483,648).

### 4.2 Issuance Formula

```
tranche = lookup_band(difficulty_ratio)   // floor <= ratio < ceiling
delta   = difficulty_ratio - tranche.floor
amount  = delta * tranche.base_reward * multiplier
final   = max(1, round(amount))
```

| Parameter | Source | Description |
|-----------|--------|-------------|
| `difficulty_ratio` | ShareReport wire field | share_difficulty / network_difficulty (f64) |
| `tranche` | Config lookup | Band whose [floor, ceiling) contains ratio |
| `delta` | Computed | Distance above tranche floor |
| `base_reward` | Tranche config | Per-tranche scaling factor (u64) |
| `multiplier` | Message type | 1 for ShareReport, `block_bonus_multiplier` for BlockFoundReport |

Floor of 1 ehash enforced for any valid share.

### 4.3 Difficulty Tranches

```rust
struct DifficultyTranche {
    floor: f64,        // inclusive lower bound
    ceiling: f64,      // exclusive upper bound
    base_reward: u64,  // reward scaling factor
    weight: f64,       // redemption weight (controls sat pool allocation)
}
```

**Default** (single tranche): `[0.0, 1.0)` with base_reward=1,000,000 and weight=1.

**Design properties**:
- Higher tranches have lower `base_reward` → supply compression (fewer tokens per unit of high-difficulty work)
- Higher tranches have higher `weight` → larger sat pool share at redemption
- Net effect: high-difficulty tokens are scarce but individually more valuable

**Validation rules**:
- Sorted by floor (ascending)
- No overlap: `t[i].ceiling <= t[i+1].floor`
- Each band: `floor < ceiling`
- `base_reward > 0`, `weight > 0`

### 4.4 Redemption: Weighted Tranche Ratios

When keysets transition to MELTING, each tranche receives an independent `ehash_to_sat` ratio:

```
fee_sats        = source_sats * mint_fee_percent / 100
available_sats  = source_sats - fee_sats
weighted_total  = Σ(weight_i * issued_ehash_i)    // all tranches

For each tranche i:
  pool_share_i      = (weight_i * issued_ehash_i) / weighted_total
  tranche_available = floor(pool_share_i * available_sats)
  ratio_i           = tranche_available / issued_ehash_i
```

Ratios are **immutable** for the lifetime of the Melting window:
```
payout_sats = floor(ehash_amount * ratio_i)
```

### 4.5 Economic Properties

| Property | Behavior |
|----------|----------|
| Variance exposure | Miner (per keyset period) |
| Operator revenue | `mint_fee_percent` (default 2%) per payout event |
| Block bonus | `block_bonus_multiplier` (default 100x) for block-finding shares |
| Forfeiture | Unredeemed tokens after melting window → operator revenue |
| Privacy | Cashu blind signatures: mint cannot link issuance to redemption |
| Transferability | Bearer tokens, sendable via Cashu token format |

---

## 5. Keyset Lifecycle State Machine

### 5.1 States

```
                         [Block Found]
ACTIVE ──────────────────────────────────────────> CALCULATING
   │                                                    │
   │                                                    │ [Orphaned]
   │                                                    ▼
   │                                                ORPHANED ──┐
   │                                                    ^      │
   │                                                    │      │ [re-org chain]
   │                                                    └──────┘
   │                                                    │
   │ [LN Payment ≥ threshold]                           │ [100 blocks confirmed]
   │                                                    │
   └────────────> CALCULATING ──────────────────────────┴──> MELTING ──> EXPIRED
                  (instant for LN)                              │
                                                                │ [timeout]
                                                                ▼
                                                            EXPIRED
```

### 5.2 State Definitions

**ACTIVE**: Accepting new share tokens. One keyset per tranche is ACTIVE simultaneously. Tracks `total_issued_ehash`.

**CALCULATING**: Computing payout ratio.
- BlockFound trigger: waiting for 100 confirmations + coinbase query
- LnPayment trigger: instant (amount already known)
- Fields: `trigger`, `started_at`, `started_at_height`

**ORPHANED**: Block was reorged. Tokens bucket with next confirmed payout.
- Fields: `orphaned_at`, `original_block_hash`

**MELTING**: Users can redeem tokens at fixed ratio.
- Fields: `ehash_to_sat_ratio`, `available_sats`, `total_ehash`, `min_melt_sats`, `bucketed_keysets`, `paid_out_sats`, `redeemed_ehash`
- Duration: `melting_expiry_blocks` (default 2016 ≈ 2 weeks)

**EXPIRED**: Redemption window closed. Unredeemed tokens forfeited.
- Fields: `expired_at`, `unredeemed_ehash`, `unredeemed_sats`

### 5.3 Payout Triggers

```rust
enum PayoutTrigger {
    BlockFound {
        block_hash: [u8; 32],
        prev_hash: [u8; 32],
        found_at_height: u64,
    },
    LnPayment {
        payment_hash: [u8; 32],
        amount_sats: u64,
    },
    DifficultyRetarget {
        retarget_height: u64,
        new_difficulty: f64,
    },
}
```

### 5.4 Payout Calculation

**Block Found**:
1. Wait for 100 confirmations
2. Query coinbase value from Bitcoin RPC
3. `fee_sats = coinbase_sats * mint_fee_percent / 100`
4. `available_sats = coinbase_sats - fee_sats`
5. Calculate weighted ratios per tranche
6. Transition to MELTING

**LN Payment**:
1. Inbound BOLT12 payment ≥ `ln_liquidity_threshold_sats`
2. Immediate calculation (no confirmation wait)
3. Same ratio formula as above
4. Immediate transition to MELTING

### 5.5 Orphan Handling

**Detection**: `ChainTipUpdate.prev_hash` doesn't match expected chain tip; confirmed via Bitcoin RPC `getblock`.

**Bucketing**: Orphaned keysets accumulate in a bucket. When the next block confirms, all bucketed orphans share that block's payout (combined `total_ehash`, single ratio).

**Chaining**: If the next block is also orphaned, the bucket grows until a block finally confirms.

---

## 6. HTTP API

### 6.1 Standard Cashu NUT Endpoints (CDK-provided)

| Method | Path | Description |
|--------|------|-------------|
| GET | `/v1/info` | Mint info, supported NUTs |
| GET | `/v1/keysets` | List all keysets |
| GET | `/v1/keys` | Active keyset public keys |
| GET | `/v1/keys/{keyset_id}` | Keys for specific keyset |
| POST | `/v1/mint/quote/ehash` | Create mint quote |
| GET | `/v1/mint/quote/ehash/{quote_id}` | Check quote status |
| POST | `/v1/mint/ehash` | Mint tokens from paid quote |
| POST | `/v1/swap` | Swap tokens (denomination change) |
| POST | `/v1/melt/quote/ehash` | Create melt quote |
| POST | `/v1/melt/ehash` | Execute melt (burn tokens, pay LN invoice) |

### 6.2 NUT-28: Quote Discovery by Pubkey

`POST /v1/mint/quote/ehash/pubkey`

Authenticated lookup of quotes belonging to a miner's pubkey.

**Request**:
```json
{
  "pubkey": "02a1b2c3...33-bytes-hex",
  "timestamp": 1700000000,
  "signature": "64-bytes-hex-BIP340-Schnorr",
  "unit": "ehash",
  "state": "PAID"
}
```

**Signature message**: `SHA256("quote_lookup" || pubkey_bytes || timestamp_string || unit_or_empty || state_or_empty)`

**Validation**: Timestamp must be within ±300 seconds of server time.

### 6.3 Keyset Lifecycle Endpoints

`GET /v1/keysets/lifecycle` — List all keysets with state and melt info.

`GET /v1/keysets/lifecycle/{keyset_id}` — Single keyset detail.

`POST /v1/keysets/melt/preview` — Preview melt without executing:
```json
// Request
{ "keyset_id": "00def456", "ehash_amount": 5000 }

// Response
{
  "keyset_id": "00def456",
  "ehash_amount": 5000,
  "sat_amount": 415,
  "ehash_to_sat_ratio": 0.083,
  "allowed": true,
  "reason": null
}
```

### 6.4 BOLT12 Funding Offer

`GET /v1/info/bolt12-offer` — Returns the mint's BOLT12 offer for triggering keyset rotation.

### 6.5 Tranche Configuration

`GET /v1/tranches` — Returns array of `{floor, ceiling, base_reward, weight}`.

### 6.6 Middleware Stack

1. **GovernorLayer** — per-IP rate limiting (default 120 req/min, HTTP 429)
2. **RequestBodyLimitLayer** — 1 MB body limit (HTTP 413)
3. **CompressionLayer** — gzip/deflate/br response compression
4. **TraceLayer** — request/response tracing

---

## 7. Melt Flow

### 7.1 Prerequisites

- Target keyset is in MELTING state
- Melt window not expired
- LDK Lightning node running with open channel(s)
- User holds ehash tokens under target keyset
- BOLT11 invoice denominated in correct sat amount

### 7.2 Sequence

```
Wallet → POST /v1/melt/quote/ehash (keyset_id, ehash_amount, bolt11)
  Mint: validate state, compute sat_amount = ehash * ratio, check min/max/expiry
  Mint: estimate LN fee via LDK
  Mint → MeltQuoteResponse (quote_id, amount, fee_reserve)

Wallet → POST /v1/melt/ehash (quote_id, proofs[])
  Mint: re-validate all constraints
  Mint: verify and burn proofs (CDK)
  Mint: pay BOLT11 via LDK (max_fee = sat_amount/100, 60s timeout)
  Mint: record_redemption (atomic: paid_out_sats += sat_amount, redeemed_ehash += amount)
  Mint → MeltResponse (paid=true, payment_preimage)
```

### 7.3 Atomicity

- LN payment attempted **first**
- `record_redemption` called **only after** LN success
- On LN failure: no state change, proofs restored to user
- Prevents: liquidity decremented without user receiving sats

### 7.4 Melt Request Format

```json
{
  "keyset_id": "00abc123def456",
  "ehash_amount": 50000,
  "bolt11": "lnbc500n1pj..."
}
```

---

## 8. Iroh P2P Connectivity Layer

### 8.1 ALPN Protocol Identifiers

| ALPN | Purpose |
|------|---------|
| `/ehash/rpc/1` | JSON-newline RPC (daemon control) |
| `/ehash/sv2/1` | Stratum V2 tunneled over QUIC |

### 8.2 Services

**EhashMintService**:
- `get_balance()` → TokenBalance
- `get_keyset_states()` → Vec<KeysetState>
- `create_melt_quote()` → MeltQuoteResponse
- `execute_melt()` → MeltResult
- `health_check()` → ServiceHealth
- `pair()` → PairAck
- `generate_bolt11()` → GenerateBolt11Response
- `check_payment()` → CheckPaymentResponse

**EhashJdcService**:
- `get_mining_status()` → MiningStatus
- `health_check()` → ServiceHealth
- `pair()` → PairRequest → PairAck

**EhashTranslatorService**:
- `get_status()` → TranslatorStatus
- `health_check()` → ServiceHealth

### 8.3 Identity & Key Management

- Ed25519 secret key persisted at `<config_dir>/iroh.key`
- NodeId derived and written to `<config_dir>/iroh.node_id`
- Generated fresh on first run; reused across restarts
- Keys are 0600 permissions (Unix)

### 8.4 Admission Control

| Mode | Behavior |
|------|----------|
| Open | Accept any connection (dev/testing) |
| Allowlist | Only pre-registered NodeIds |
| PairThenAllowlist (default) | Pair token flow → auto-add to allowlist |

**Pair token flow**:
1. Daemon generates 32-byte random token (64 hex chars)
2. Token valid for 600 seconds (10 minutes)
3. Client presents token via `pair()` RPC
4. On success: client's NodeId added to persistent allowlist
5. Token consumed (single-use)

### 8.5 QR Pairing Format

```
ehash://connect?ticket=<iroh_node_ticket>&pair=<64-hex-char-token>
```

### 8.6 iroh-tunnel Binary

Bridges TCP (translator upstream) to remote Iroh endpoint:
```
iroh-tunnel --remote <node_id> --listen-port 33333
```
Enables SV2 traffic to traverse NAT without port forwarding.

---

## 9. Mobile Protocol

### 9.1 Request Envelope (tagged union)

```json
{"method": "Pair", "params": {"pair_token": "...", "phone_node_id": "...", "hpub": "..."}}
{"method": "GetMiningStatus"}
{"method": "GetTokens"}
{"method": "GetKeysetStates"}
{"method": "Melt", "params": {"ehash_amount": 1000, "keyset_id": null, "bolt11": "lnbc..."}}
{"method": "StreamLogs", "params": {"filter": "info"}}
```

### 9.2 Response Envelope

```json
{"type": "PairAck", "data": {"daemon_name": "...", "node_id": "...", "version": "..."}}
{"type": "MiningStatus", "data": {"is_mining": true, "hashrate": 500000000000.0, ...}}
{"type": "TokenBalance", "data": {"total_ehash": 50000, "tranches": [...], "estimated_sats": 4150}}
{"type": "Error", "data": {"code": 400, "message": "Invalid token"}}
```

### 9.3 Push Events (daemon → client)

```json
{"event": "NewTokens", "data": {"ehash_amount": 1024, "tranche_index": 0}}
{"event": "KeysetStateChanged", "data": {"keyset_id": "00abc", "new_state": "Melting"}}
{"event": "MeltComplete", "data": {"sat_amount": 500, "payment_hash": "..."}}
{"event": "Disconnecting", "data": {"reason": "shutdown"}}
```

### 9.4 Auto-Melt

The mobile client tracks keyset state transitions. When a keyset transitions to MELTING, the `LifecycleTracker` emits an `AutoMeltAction` if auto-melt is enabled, triggering automatic token redemption.

---

## 10. Data Model

### 10.1 Quote Lifecycle

```
Share arrives → Quote created as PAID → Miner redeems → ISSUED → (expiry if unredeemed: 24h)
```

Unlike standard Cashu (quotes start UNPAID awaiting payment), ehash quotes are immediately PAID because proof-of-work IS the payment.

### 10.2 Token Format

Tokens use standard Cashu format (`cashuB...` V4 encoding):
- Encodes: mint URL, unit ("ehash"), proofs, optional memo
- Each proof: `{amount, id (keyset_id), secret, C (signature)}`
- Transferable via copy-paste or QR code
- Receiving always performs a swap to prevent double-spend

### 10.3 Database Schema (SQLite)

**ehash-specific tables** (prefixed `ehash_` to avoid CDK collision):

| Table | Key | Purpose |
|-------|-----|---------|
| `ehash_keysets` | keyset_id | State, total_issued_ehash, tranche_index |
| `ehash_keyset_calculating` | keyset_id | Trigger (JSON), started_at, started_at_height |
| `ehash_keyset_orphaned` | keyset_id | orphaned_at, original_block_hash |
| `ehash_keyset_melting` | keyset_id | ratio, available/paid_out sats, redeemed_ehash |
| `ehash_keyset_expired` | keyset_id | expired_at, unredeemed_ehash/sats |
| `ehash_keyset_bucketed` | composite | Many-to-many orphan→melting mapping |
| `ehash_orphan_bucket` | keyset_id | Orphans awaiting bucketing |
| `ehash_chain_tips` | height | prev_hash (canonical chain tracking) |

CDK manages its own tables for quotes, proofs, and keyset keys.

---

## 11. Configuration Reference

### 11.1 Section Summary

| Section | Purpose | Required |
|---------|---------|----------|
| `[sv2]` | Noise listener for JDC | Yes |
| `[mint]` | HTTP API and token params | Yes |
| `[database]` | SQLite/Postgres storage | Yes |
| `[bitcoin_rpc]` | Orphan detection | No (solo mode needs it) |
| `[ldk]` | Lightning melt payouts | No (needed for melting) |
| `[keyset]` | Lifecycle state machine params | Yes |
| `[[tranches]]` | Difficulty band array | Yes (default: single) |
| `[rate_limit]` | DoS protection | No |
| `[logging]` | Structured logging | No |

### 11.2 Key Parameters

| Parameter | Default | Description |
|-----------|---------|-------------|
| `sv2.listen_port` | 34266 | Noise listener for JDC |
| `mint.listen_port` | 8092 | HTTP API port |
| `mint.base_reward` | 1,000,000 | Ehash per share at network difficulty |
| `mint.block_bonus_multiplier` | 100 | Multiplier for block-finding shares |
| `mint.quote_expiry_secs` | 86,400 | Quote validity (24h) |
| `keyset.coinbase_maturity_blocks` | 100 | Bitcoin consensus rule |
| `keyset.melting_expiry_blocks` | 2,016 | Melt window (~2 weeks) |
| `keyset.ln_liquidity_threshold_sats` | 1,000,000 | LN trigger threshold |
| `keyset.mint_fee_percent` | 2.0 | Operator fee |
| `keyset.default_min_melt_sats` | 1,000 | Minimum melt |
| `rate_limit.global_rpm` | 120 | HTTP rate limit per IP |

### 11.3 Environment Variable Override

Pattern: `EHASH_MINT__<SECTION>__<FIELD>=value`

Example: `EHASH_MINT__KEYSET__MINT_FEE_PERCENT=1.5`

---

## 12. Trust Model

### 12.1 Trust Boundary

The ehash mint is **custodial**. It issues blind-signed tokens backed by future or realized mining revenue. Miners trust the mint to:

1. Accurately credit shares (verifiable: share difficulty is cryptographic)
2. Honor token redemptions when keyset matures
3. Not inflate supply beyond collected revenue

### 12.2 Privacy Guarantees

- **Unlinkability**: Blind signatures prevent correlating issuance to redemption
- **No accounts**: Identity is a disposable keypair
- **No spending profiles**: Mint knows aggregate issuance but not per-miner spending

### 12.3 Threat Surface

| Threat | Mitigation |
|--------|------------|
| Duplicate share submission | `share_hash` deduplication set |
| DoS (connection flood) | `max_connections`, handshake timeout (30s) |
| DoS (HTTP) | Rate limiting (120 rpm/IP), body size limit (1MB) |
| Share withholding | Statistical detection (expected vs actual submission rate) |
| Band-boundary gaming | Delta-from-floor formula (no discontinuous jumps) |
| Quote enumeration | NUT-28 BIP340 signature authentication |
| Melt race condition | Atomic `try_record_redemption` (check + decrement) |
| LN payment failure | Payment-before-record ordering; proofs restored on failure |

---

## 13. Testing Strategy

### 13.1 E2E Test Coverage (22 scenarios)

| Category | Tests | What's Validated |
|----------|-------|------------------|
| Core pipeline | quote_flow, quote_to_token, melt_flow | Share → PAID quote → token → melt via LN |
| Multi-miner | multi_miner | Quote isolation, proportional balances |
| Solo mining | solo_mining, pool_solo_fallback | BlockFoundReport, coinbase maturity, mode switch |
| Orphan handling | orphan_detection, double_orphan | Reorg detection, bucket chaining |
| Keyset lifecycle | keyset_expiry, bolt12_rotation | State transitions, expiry forfeiture |
| Concurrency | concurrent_melts | Race condition safety (paid_out never exceeds available) |
| Connectivity | jdc_reconnect, mint_connection_setup | Noise handshake, reconnection resilience |
| Iroh P2P | iroh_connectivity, iroh_admission, iroh_mobile, iroh_mint_rpc | Transport, pairing, RPC |
| LDK management | ldk_management_api | Payment queries, channel ops, wallet |
| Failure modes | bitcoin_rpc_failure | Graceful degradation |

### 13.2 Dev Environment (ehash-dev)

Full local stack orchestrator:
- Bitcoin Core (regtest, IPC)
- SV2 Pool + JDS
- ehash-jdc + ehash-translator + ehash-mint
- LND + CLN (for BOLT12/channel testing)
- Mujina miner (configurable share rate)
- Deterministic wallets (reproducible from data_dir)
- Dynamic port allocation via portalloc

---

## 14. Deployment Architecture

### 14.1 Minimal Production Stack

```
[Miner ASICs] → [ehash-translator] → [ehash-jdc] → [SV2 Pool]
                                           │
                                           ▼
                                     [ehash-mint]
                                     ├── SQLite DB
                                     ├── LDK Node (Lightning)
                                     └── Bitcoin Core RPC
```

### 14.2 Network Exposure

| Service | Port | Exposure |
|---------|------|----------|
| Translator (SV1) | 3333 | LAN (miners connect here) |
| ehash-mint HTTP | 8092 | Reverse proxy (TLS) or localhost |
| ehash-mint Sv2 | 34266 | localhost only (JDC connects) |
| LDK P2P | 9735 | Public (Lightning peers) |
| Iroh | ephemeral | NAT-traversing (discovery via DHT) |

### 14.3 Key Management

| Key | Purpose | Storage |
|-----|---------|---------|
| Sv2 authority keypair | Noise NX authentication | Config file (hex) |
| CDK mint seed | Token signing key derivation | Config or derived from authority key |
| LDK seed | Lightning wallet | LDK storage directory |
| Iroh Ed25519 key | P2P identity | `<config_dir>/iroh.key` |
| Miner hpub keypair | Mining identity | `~/.ehash/wallet.json` |

---

## 15. Protocol Flow Summary

The complete mining-to-redemption lifecycle:

1. **Connect**: Miner provides hpub in `mining.authorize`. Translator parses it and sends `RegisterChannelPubkey` to JDC.

2. **Mine**: Miner submits valid shares via SV2. JDC validates shares and sends `ShareReport` (73 bytes each) to mint over Noise channel.

3. **Quote**: Mint classifies share by difficulty tranche, computes ehash amount, creates pre-paid CDK MintQuote keyed to miner's pubkey.

4. **Mint tokens**: Wallet queries quotes via NUT-28 (BIP340 authenticated), redeems paid quotes for blind-signed ecash tokens.

5. **Transfer** (optional): Tokens are bearer instruments. `ehash send` creates Cashu token string; `ehash receive` swaps at mint to prevent double-spend.

6. **Keyset rotation**: Block found (solo) or LN payment ≥ threshold (pool) triggers rotation. Active keyset transitions toward MELTING; new keyset becomes active.

7. **Melt**: Wallet provides BOLT11 invoice + token proofs. Mint validates keyset state, burns proofs, pays invoice via LDK, records redemption atomically.

8. **Expiry**: Unredeemed tokens after `melting_expiry_blocks` are forfeited. Sats remain with operator.
