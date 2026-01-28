# ehash Roadmap

High-level project goals and status for the ehash mining protocol implementation.

## Current Status

### Completed
- [x] **ehash-core**: EhashPubkey type, bech32 "hpub" encoding, username parsing
- [x] **ehash-sv2**: Simplified Sv2 message protocol (ShareReport, BlockFoundReport, RegisterChannelPubkey)
- [x] **sv2-apps fork patches**: JDC and Translator modified to forward hpub via `user_identity`
- [x] **ehash-dev**: Test environment orchestration (bitcoind, pool, JDS, JDC, translator, mujina, ehash-mint)
- [x] **Phase 1**: Simplified fork maintenance (using user_identity instead of TLV extensions)
- [x] **ehash-mint crate**: Full implementation with CDK, Sv2 Noise, and HTTP API
- [x] **Phase 3**: JDC → Mint connection with Noise protocol, buffering, and fallback
- [x] **Phase 6**: NUT-28 quote discovery endpoint and ehash-cli wallet

### In Progress
- [ ] **Phase 3 Testing**: E2E integration tests with ehash-dev
- [ ] **Phase 6 Testing**: E2E test: mine shares -> query quotes -> redeem -> verify balance

---

## Development Track Overview

```
Phase 1 ─────┬──────> Phase 2 ──> Phase 3 ──> Phase 4 ──> Phase 6
             │                                    │
             └──────> Phase 5 ───────────────────┘
                    (worktree)                (merge)
```

- **Main track** (Phases 1→2→3→4→6): Fork setup, Mint, E2E Flow, Keyset Lifecycle, NUT-28
- **Parallel track** (Phase 5): Pool support in separate worktree, merges after Phase 4

---

## Phase 1: Simplify Fork Maintenance ✅ COMPLETE

**Goal**: Minimize changes to sv2-apps fork. Use existing SV2 `user_identity` field with hpub validation instead of custom TLV extensions.

**Rationale**: The ehash pubkey can be transmitted via the standard `user_identity` field using format `hpub1...workername`. This eliminates the need for TLV extension hooks.

### sv2-apps Fork Patches

The following minimal patches were applied to the sv2-apps fork:

**Translator (`translator-sv2`):**
- Forwards miner's `user_identity` (containing hpub) to upstream JDC
- Does NOT aggregate upstream channels (1:1 downstream:upstream mapping preserves each miner's pubkey)

**JDC (`jd-client`):**
- Parses hpub from `user_identity` on channel setup
- Stores channel_id → EhashPubkey mapping
- Sends share reports to configured ehash-mint endpoint on valid shares

### Tasks
- [x] Configure translator to pass through `user_identity` field
- [x] Configure translator for 1:1 channel mapping (no aggregation)
- [x] JDC parses/validates hpub from `user_identity`
- [x] JDC stores channel_id -> pubkey mapping
- [x] Update ehash-dev to use patched sv2-apps binaries

**Commit**: `6f3830a` - refactor: simplify ehash to use user_identity instead of TLV extensions

---

## Phase 2: Mint Integration & Share Protocol ✅ COMPLETE

**Goal**: Complete the ehash-mint daemon with CDK integration and Sv2 protocol support.

### Architecture
```
[SV1 Miner] ──> [Translator] ──> [JDC] ──> [Pool]
                                   │
                          (async channel)
                                   │
                                   v
                          [ehash-mint task]
                                   │
                         (ShareReport/BlockFoundReport)
                                   │
                                   v
                            [ehash-mint]
                                   │
                          (Cashu HTTP API)
                                   │
                            [Miner Wallet]
```

### ehash-sv2 Message Protocol

Fire-and-forget design: JDC sends, mint processes, no acknowledgment needed.

**Wire Format (73 bytes for both message types):**
```
+-------------------+--------+------------------------------------------+
| Field             | Bytes  | Description                              |
+-------------------+--------+------------------------------------------+
| pubkey            | 33     | Miner's compressed secp256k1 pubkey      |
| share_hash        | 32     | SHA256d hash of the share (deduplication)|
| difficulty_ratio  | 8      | share_difficulty / network_difficulty    |
+-------------------+--------+------------------------------------------+
```

**Message Types:**
- `ShareReport` (0x00): Regular share submission
- `BlockFoundReport` (0x01): Share that found a block

**Key design decisions:**
- `difficulty_ratio` pre-computed by JDC (avoids scaling issues with large network difficulty)
- Block found status encoded in message type (saves 1 byte, cleaner semantics)
- No timestamp, channel_id, sequence_number (mint doesn't need them)
- Extension type: 0x0100

### Amount Calculation

```
amount = difficulty_ratio * base_reward * multiplier
```

Where `multiplier` is `block_bonus_multiplier` if BlockFoundReport, otherwise 1.
Minimum amount is always 1 ehash per valid share.

### Tasks
- [x] Create `ehash-sv2` crate with message protocol
- [x] Define `ShareReport` and `BlockFoundReport` message types
- [x] Add `CompressedPubKey` type to stratum fork (33-byte compressed secp256k1)
- [x] Implement amount calculation with block bonus multiplier
- [x] Create `QuoteManager` for tracking quotes (in-memory stub)
- [x] Integrate CDK for actual ecash minting
- [x] Create PAID quotes with payment type "ehash" on valid shares
- [x] Implement Sv2 Noise protocol handshake
- [x] Implement Sv2 framing with StandardNoiseDecoder
- [x] Add ehash-mint to ehash-dev orchestration
- [x] Serve standard Cashu HTTP API via cdk-axum

---

## Phase 3: JDC <> Mint E2E Flow ✅ COMPLETE (Testing In Progress)

**Goal**: Complete functional flow from SV1 miner through the full stack with validated e2e tests.

### JDC ehash Integration

The JDC `ehash_mint` module provides:
- `EhashPubkeyStore`: Maps (downstream_id, channel_id) → EhashPubkey
- `ShareReportData`: Internal representation (pubkey + hash + ratio + block_found)
- `ShareReportSender`: Enum with Active/Inactive variants for clean no-op when not configured
- Bounded async channel (10k capacity) for non-blocking share reports
- `start_mint_task()`: Dedicated task for mint communication
- `create_share_report()`: Helper for creating reports from validation data

**Non-blocking design:**
1. Share validation happens on hot path
2. Share data sent through async channel (try_send, non-blocking)
3. Dedicated task handles Noise connection to mint
4. Aggressive retry (1s initial, 5s max backoff) with buffering (10k reports)
5. Fallback to JSON log file after 30s of connection failure with full buffer

**JDC share reporting flow:**
1. Share validated → capture `share_hash` and `block_found` from `ShareValidationResult`
2. Look up ehash pubkey from `EhashPubkeyStore` using (downstream_id, channel_id)
3. Calculate `difficulty_ratio = channel_target.difficulty_float() / network_target.difficulty_float()`
4. Create `ShareReportData` and call `try_send()` on the report sender
5. Dedicated task converts to wire format and sends over Noise connection

**ehash-mint Noise listener:**
1. Accept TCP connections from JDC
2. Perform Noise NX handshake as responder (using authority keypair)
3. Decode incoming `ShareReport`/`BlockFoundReport` frames
4. Route to share processing channel for quote creation

### Structured JSON Logging

Both sides emit structured JSON logs for integration testing:

**JDC events:**
- `ehash.report.queued` - Report entered channel
- `ehash.report.sent` - Report sent to mint
- `ehash.report.buffered` - Report buffered (connection down)
- `ehash.connection.established` - Noise connection succeeded
- `ehash.connection.failed` - Connection attempt failed
- `ehash.fallback.written` - Report written to fallback file

**ehash-mint events:**
- `ehash.connection.accepted` - New JDC connection
- `ehash.handshake.complete` - Noise handshake succeeded
- `ehash.report.received` - ShareReport/BlockFoundReport received
- `ehash.report.processed` - Report sent to processing channel

### Tasks
- [x] Add `ehash_mint` config to JDC (sv2-apps fork)
- [x] Create `EhashPubkeyStore` for channel → pubkey mapping
- [x] Create async channel for non-blocking share reports
- [x] Create dedicated task for mint communication
- [x] Store hpub in `EhashPubkeyStore` after channel opens
- [x] Wire up share validation to send reports through channel
- [x] Implement Noise client connection to mint in dedicated task
- [x] Add buffering with aggressive retry and file fallback
- [x] Add structured JSON logging for integration testing
- [x] ehash-mint Noise listener with frame decoding
- [ ] E2E test: share submitted → quote created → verifiable by pubkey
- [ ] Add ehash-dev scenario for multi-miner testing
- [ ] Test block bonus multiplier on block-finding shares

### Test Scenarios
- [ ] SV1 miner connects with `hpub1...worker1` username
- [ ] Translator forwards hpub in upstream channel's `user_identity`
- [ ] JDC parses pubkey and stores channel mapping
- [ ] JDC sends ShareReport to mint on valid share
- [ ] JDC sends BlockFoundReport when block is found
- [ ] Mint creates PAID quote for miner's pubkey
- [ ] Multi-miner scenario with distinct hpubs

---

## Phase 4: Keyset Lifecycle Management

**Goal**: Implement keyset rotation and state machine tied to payout events, enabling proper ehash valuation and redemption.

### Keyset States

| State | Allowed Operations | Exit Trigger |
|-------|-------------------|--------------|
| **ACTIVE** | Mint (PAID quotes only), Swap (ehash↔ehash) | Payout event or difficulty adjustment |
| **CALCULATING** | None (frozen) | Valuation calculation complete |
| **PAYOUT** | Melt only (ehash → LN or ecash) | Configurable window elapsed (default 2 weeks) |
| **EXPIRED** | None (strict - tokens unspendable) | Permanent |

### State Diagram
```
ACTIVE ──(payout/diff adj)──> CALCULATING ──(valuation done)──> PAYOUT ──(window elapsed)──> EXPIRED
```

Multiple keysets can be in PAYOUT state simultaneously.

### Payout Triggers

| Daemon | Event | Detection |
|--------|-------|-----------|
| **Pool** | Block found | Coinbase received by pool's wallet |
| **JDC** | Lightning payout | LN payment received by Mint's LN node |

### Difficulty Adjustment

Network difficulty change triggers keyset rotation:
1. Current ACTIVE keyset → CALCULATING
2. New keyset created in ACTIVE state
3. Old keyset proceeds through CALCULATING → PAYOUT

### Valuation Formula (CALCULATING → PAYOUT)

```
sats_per_ehash = (total_payout_sats - operator_fee) / total_ehash_minted
```

- `operator_fee`: Configurable (percentage or flat sats)
- Calculation runs automatically on CALCULATING entry

### Protocol Messages (Pool/JDC → Mint)

Extend protocol with:
- `PayoutReceived { amount_sats, source: "block" | "lightning", keyset_id }`
- `DifficultyAdjusted { old_difficulty, new_difficulty, block_height }`

### Tasks
- [ ] Extend ehash-mint with keyset state machine
- [ ] Pool <> Mint: Signal block found event
- [ ] JDC <> Mint: Monitor LN node for incoming payments
- [ ] Implement keyset rotation on payout event (new ACTIVE, old → CALCULATING)
- [ ] Implement keyset rotation on network difficulty adjustment
- [ ] Enforce operation restrictions per keyset state
- [ ] Valuation calculation with configurable operator fee
- [ ] Configurable PAYOUT window duration (default 2 weeks)
- [ ] Automatic PAYOUT → EXPIRED transition
- [ ] Strict expiry enforcement (no operations after EXPIRED)
- [ ] Support multiple keysets in PAYOUT state simultaneously
- [ ] E2E test: mine shares → payout → keyset rotates → calculate → melt ehash
- [ ] E2E test: difficulty adjustment triggers keyset rotation
- [ ] E2E test: expired keyset rejects melt operations

---

## Phase 5: Pool Ehash Support (Parallel)

**Goal**: Add ehash pubkey support to the Pool daemon (for pools that don't use JDC).

**Development**: This phase runs in parallel with Phases 2-4 in a separate git worktree. See [Parallel Development](#parallel-development-with-git-worktrees) section.

### Tasks
- [ ] Patch sv2-apps pool to parse hpub from `user_identity` in channel setup
- [ ] Store channel_id -> pubkey mapping in pool
- [ ] Pool sends ShareReport/BlockFoundReport to mint on valid shares
- [ ] Block detection and `PayoutReceived` signaling to mint
- [ ] E2E test: miner -> pool -> mint quote creation -> keyset rotation on block

---

## Phase 6: NUT-28 Quote Discovery & Token Redemption ✅ COMPLETE

**Goal**: Implement NUT-28 (third-party mint quotes) so miners can discover their quotes and redeem them for ecash tokens.

**Reference**: https://github.com/cashubtc/nuts/pull/329

### NUT-28 Endpoint
```
POST /v1/mint/quote/ehash/pubkey
```

Request:
```json
{
  "pubkey": "<hex-encoded secp256k1 pubkey>",
  "timestamp": <unix_timestamp>,
  "signature": "<BIP340 schnorr signature>",
  "unit": "<optional unit filter>",
  "state": "<optional state filter, e.g., 'PAID'>"
}
```

Signature message: `SHA256("quote_lookup" || pubkey || timestamp || unit || state)`

### Implementation Details

**ehash-mint HTTP Server** (`crates/ehash-mint/src/http/`):
- NUT-28 endpoint at `POST /v1/mint/quote/ehash/pubkey`
- BIP340 Schnorr signature verification using `bitcoin::secp256k1`
- Timestamp freshness check (5 minute window)
- Filters: pubkey (required), unit (optional), state (optional)
- Returns list of `MintQuoteResponse` objects

**ehash-cli Wallet** (`crates/ehash-cli/`):
- `ehash wallet init` - Generate new secp256k1 keypair
- `ehash wallet show` - Display pubkey in hex and hpub format
- `ehash wallet import <key>` - Import existing secret key
- `ehash quotes list [--mint <url>] [--state <state>]` - Query quotes by pubkey
- `ehash quotes show <quote_id>` - Show quote details
- `ehash mint <quote_id>` - Redeem a specific quote for tokens
- `ehash mint --all` - Redeem all PAID quotes for tokens
- `ehash balance` - Show token balance
- `ehash config show/set` - Configuration management

**Token Redemption Flow** (`crates/ehash-cli/src/mint.rs`):
1. Query active ehash keyset from mint (`GET /v1/keysets`)
2. Get keyset public keys (`GET /v1/keys/{keyset_id}`)
3. Generate `PreMintSecrets` (random secrets + blinding factors)
4. Send mint request (`POST /v1/mint/ehash`) with blinded messages
5. Receive blind signatures from mint
6. Unblind signatures to construct proofs using `construct_proofs()`
7. Store proofs in `tokens.json` alongside wallet

**Storage**:
- Wallet: `~/.ehash/wallet.json` (keypair)
- Tokens: `~/.ehash/tokens.json` (ecash proofs)
- Config: `~/.ehash/config.toml` (mint_url, etc.)

### Tasks
- [x] Implement NUT-28 endpoint in ehash-mint
- [x] BIP340 signature verification for quote lookup requests
- [x] Filter quotes by pubkey, unit, state
- [x] `ehash-cli quotes list` command for miners to discover their quotes
- [x] QuoteManager integrated with CDK Mint for real quote storage
- [x] HTTP server started alongside Sv2 listener in daemon
- [x] Token minting module with CDK integration (`MintRedeemer`)
- [x] `ehash mint` command for quote redemption
- [x] `ehash balance` command for token balance display
- [x] Token storage (`TokenStore` with `tokens.json`)
- [ ] E2E test: mine shares -> query quotes by pubkey -> redeem -> verify balance

---

## Parallel Development with Git Worktrees

Phase 5 (Pool Support) can be developed in parallel with Phases 2-4 since Pool and JDC are independent daemons that share the same user_identity parsing approach from Phase 1.

### Worktree Setup

After Phase 1 completes, create a worktree for Pool development:

```bash
# From the main e# directory
git worktree add ../e#-pool feature/ehash-pool

# Work on Pool in the parallel directory
cd ../e#-pool
# ... develop Phase 5 ...
```

### Branch Strategy

| Branch | Purpose | Worktree Location |
|--------|---------|-------------------|
| `main` | Primary development (Phases 1→2→3→4→6) | `e#/` |
| `feature/ehash-pool` | Pool support (Phase 5) | `../e#-pool/` |

### Merge Points

1. **Phase 1 complete**: Create `feature/ehash-pool` branch from `main`
2. **Phase 4 complete**: Merge `feature/ehash-pool` into `main` (Pool needs keyset lifecycle)
3. **Cleanup**: `git worktree remove ../e#-pool`

### Keeping Worktrees in Sync

Periodically rebase the pool branch on main to pick up shared changes:

```bash
cd ../e#-pool
git fetch origin main
git rebase origin/main
```

---

## Future Considerations

- **Spec Proposal**: Draft formal ehash extension spec for SV2 and Cashu (NUT) upstreams
- **JDC Upstream Support**: JDC acting as ehash client to upstream pool
- **Multi-mint**: Support for miners choosing their preferred mint
- **Lightning Settlement**: Option for miners to settle ehash to Lightning directly
- **Metrics/Dashboard**: Pool operator visibility into ehash minting and keyset states
- **Keyset Analytics**: Historical data on ehash/sat ratios across keysets

---

## Testing Philosophy

Each phase includes ehash-dev e2e tests. The `ehash-dev` crate orchestrates:
- regtest bitcoind
- JDS (Job Declarator Server) from sv2-apps
- Pool from sv2-apps
- JDC from sv2-apps (patched for ehash)
- Translator from sv2-apps (patched for ehash)
- ehash-mint
- Mock/real SV1 miners (mujina)

New features require corresponding test scenarios before being considered complete.
