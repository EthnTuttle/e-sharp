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
- [x] **Phase 4.1**: Keyset lifecycle state machine (types, transitions, storage)
- [x] **Phase 4.2**: Block found trigger (BlockFoundEvent, listener integration)

### In Progress
- [ ] **Phase 4.6**: LDK Lightning integration for melt payouts
- [ ] **Phase 3 Testing**: E2E integration tests with ehash-dev (blocked - see Known Issues)
- [ ] **Phase 6 Testing**: E2E test: mine shares -> query quotes -> redeem -> verify balance

### Known Issues
- **E2E Test Blocker**: Mujina miner in `--force-rate` mode submits shares with hardcoded job_id (42) instead of real job IDs from mining.notify. The translator rejects all shares with `JobNotFound`. Need to either fix mujina, remove `--force-rate`, or use a different test approach.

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
- [ ] E2E test: share submitted → quote created → verifiable by pubkey (**BLOCKED** - see below)
- [ ] Add ehash-dev scenario for multi-miner testing
- [ ] Test block bonus multiplier on block-finding shares

### E2E Test Blocker

The E2E test (`crates/ehash-tests/tests/e2e_quote_flow.rs`) is currently blocked by a mujina miner issue:

**Problem**: When mujina runs with `--force-rate` (to generate shares quickly for testing), it submits shares with a hardcoded job_id (42) instead of using the actual job IDs from mining.notify messages. The translator rejects all shares with `JobNotFound` because its job store only contains real jobs (IDs like 12794, 12837, etc.).

**Root cause**: The `--force-rate` mode in mujina is designed for load testing and modifies share difficulty, but the shares still need valid job IDs. It appears mujina in this mode either doesn't track jobs properly or uses a default.

**Potential solutions**:
1. Remove `--force-rate` and configure very low difficulty (slower tests)
2. Fix mujina to use real job IDs even in forced mode
3. Use a different test approach (mock shares directly to mint)
4. Rebase forks to get any upstream fixes for this issue

### Test Scenarios
- [ ] SV1 miner connects with `hpub1...worker1` username
- [ ] Translator forwards hpub in upstream channel's `user_identity`
- [ ] JDC parses pubkey and stores channel mapping
- [ ] JDC sends ShareReport to mint on valid share
- [ ] JDC sends BlockFoundReport when block is found
- [ ] Mint creates PAID quote for miner's pubkey
- [ ] Multi-miner scenario with distinct hpubs

---

## Phase 4: Keyset Lifecycle Management (In Progress)

**Goal**: Implement keyset rotation and state machine tied to payout events, enabling proper ehash valuation and redemption.

**Specification**: See `specs/keyset-lifecycle.md` for detailed design.

### Keyset States

| State | Description | Exit Trigger |
|-------|-------------|--------------|
| **ACTIVE** | Issuing new tokens | Block found or LN payment ≥ threshold |
| **CALCULATING** | Computing payout ratio | 100 block confirmation (block) or instant (LN) |
| **ORPHANED** | Block was reorged | Bucketed with next confirmed block |
| **MELTING** | Users can redeem tokens | Configurable window (default 2 weeks) |
| **EXPIRED** | Unredeemed tokens forfeited | Permanent |

### State Diagram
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
   │ [LN Payment >= threshold]                         │ [100 blocks OR instant for LN]
   │                                                   │
   └────────────────> CALCULATING ─────────────────────┴──> MELTING ──> EXPIRED
                      (instant for LN)
```

### Payout Triggers

| Trigger | Detection | Wait Period |
|---------|-----------|-------------|
| **Block Found** | BlockFoundReport from JDC | 100 blocks (coinbase maturity) |
| **LN Payment** | Inbound BOLT12 payment to mint | Immediate |

### Orphan Handling

When a block is orphaned:
1. Keyset transitions: `Calculating → Orphaned`
2. Added to "orphan bucket"
3. When next block confirms:
   - Combine ehash from all bucketed keysets
   - Calculate combined ratio
   - All move to MELTING together

### Payout Calculation

```
fee_sats = payout_sats * mint_fee_percent / 100
available_sats = payout_sats - fee_sats
ehash_to_sat_ratio = available_sats / total_ehash
```

Configuration:
- `coinbase_maturity_blocks`: 100 (Bitcoin consensus)
- `melting_duration_secs`: 1,209,600 (2 weeks)
- `mint_fee_percent`: 2.0
- `ln_liquidity_threshold_sats`: 1,000,000 (1M sats)
- `default_min_melt_sats`: 1,000

### Implementation Phases

| Phase | Status | Description |
|-------|--------|-------------|
| 4.1 | ✅ Complete | Core state machine (types, transitions, storage) |
| 4.2 | ✅ Complete | Block found trigger (BlockFoundEvent, listener integration) |
| 4.3 | ✅ Complete | Chain tip tracking (ChainTipUpdate Sv2 message) |
| 4.4 | ✅ Complete | Orphan detection (Bitcoin RPC canonical hash verification) |
| 4.5 | ✅ Complete | Bitcoin RPC client module (`crates/ehash-mint/src/bitcoin/`) |
| 4.6 | 🔄 In Progress | LN integration (LDK node added, payment routing pending) |
| 4.7 | Pending | Expiry (time-limited MELTING, forfeiture) |
| 4.8 | ✅ Complete | Melt flow (ehash-cli `melt` commands: list, preview, pay) |
| 4.9 | Pending | API (keyset lifecycle endpoints) |
| 4.10 | Pending | E2E testing (blocked by mujina job_id issue) |

### New ehash-mint Module: `keyset/`

```
crates/ehash-mint/src/keyset/
├── mod.rs           # Module root
├── config.rs        # KeysetLifecycleConfig
├── state.rs         # KeysetState, PayoutTrigger, KeysetLifecycle
├── store.rs         # KeysetStore (persistence)
└── manager.rs       # KeysetLifecycleManager (coordination)
```

### New Sv2 Message: ChainTipUpdate (0x02)

Wire format (40 bytes):
```
+-------------------+--------+------------------------------------------+
| Field             | Bytes  | Description                              |
+-------------------+--------+------------------------------------------+
| prev_hash         | 32     | Previous block hash (new chain tip)      |
| height            | 8      | Current block height (little-endian u64) |
+-------------------+--------+------------------------------------------+
```

JDC forwards `SetNewPrevHash` from Template Provider to mint for confirmation tracking.

### Tasks
- [x] Create `keyset/` module with state machine types
- [x] Implement `KeysetLifecycleConfig` with defaults
- [x] Implement `KeysetState` enum with all transitions
- [x] Implement `KeysetStore` for persistence
- [x] Implement `KeysetLifecycleManager` for coordination
- [x] Add `BlockFoundEvent` type to listener
- [x] Modify noise_listener to send block found events
- [x] Add `ChainTipUpdate` message to ehash-sv2
- [x] JDC forwards SetNewPrevHash as ChainTipUpdate
- [x] Implement chain tip tracking in mint
- [x] Add Bitcoin RPC client (`crates/ehash-mint/src/bitcoin/`)
- [x] Implement orphan detection (Bitcoin RPC canonical hash verification)
- [x] Integrate LDK node (`crates/ehash-mint/src/ldk/`, `cdk-ldk-node` dependency)
- [x] Add `melt` command to ehash-cli (list, preview, pay subcommands)
- [ ] Implement orphan bucketing (combine orphaned keysets)
- [ ] Implement ratio calculation (coinbase value / total ehash)
- [ ] Wire LDK payment routing for melt payouts
- [ ] Implement MELTING expiry background task
- [ ] Enable NUT-05 melt for ehash unit
- [ ] Add keyset lifecycle API endpoints
- [ ] E2E test: block found → 100 blocks → melt tokens
- [ ] E2E test: LN payment → immediate melt
- [ ] E2E test: orphan → bucket → resolve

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
