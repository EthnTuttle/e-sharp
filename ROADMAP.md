# ehash Roadmap

High-level project goals and status for the ehash mining protocol implementation.

## Current Status

### Completed
- [x] **ehash-core**: EhashPubkey type, bech32 "hpub" encoding, username parsing
- [x] **sv2-apps fork patches**: JDC and Translator modified to forward hpub via `user_identity`
- [x] **ehash-dev**: Test environment orchestration (bitcoind, pool, JDS, JDC, translator, mujina, ehash-mint)
- [x] **Phase 1**: Simplified fork maintenance (using user_identity instead of TLV extensions)
- [x] **ehash-mint crate**: Full implementation with CDK, Sv2 Noise, and HTTP API

### In Progress
- [ ] **Phase 3**: JDC → Mint E2E Flow - Connect JDC to send share reports to mint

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
- Sends `EhashShareReport` to configured ehash-mint endpoint on valid shares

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
                          (EhashShareReport)
                                   │
                                   v
                            [ehash-mint]
                                   │
                          (Cashu HTTP API)
                                   │
                            [Miner Wallet]
```

### EhashShareReport Message

Sent from JDC to ehash-mint over Sv2 wire protocol:

| Field | Type | Description |
|-------|------|-------------|
| `pubkey` | CompressedPubKey (33 bytes) | Miner's ehash pubkey |
| `share_hash` | U256 (32 bytes) | Unique share identifier |
| `share_difficulty` | u64 | Share difficulty (scaled by 1e9) |
| `network_difficulty` | u64 | Network difficulty (scaled by 1e9) |
| `block_found` | bool | Whether this share found a block |
| `timestamp` | u64 | Unix timestamp |
| `channel_id` | u32 | Channel ID for this share |

### Amount Calculation

```
amount = (share_difficulty / network_difficulty) * base_reward * multiplier
```

Where `multiplier` is `block_bonus_multiplier` if block_found is true, otherwise 1.
Minimum amount is always 1 ehash per valid share.

### Tasks
- [x] Create `ehash-mint` crate structure
- [x] Define `EhashShareReport` message type using binary_sv2
- [x] Add `CompressedPubKey` type to stratum fork (33-byte compressed secp256k1)
- [x] Implement amount calculation with block bonus multiplier
- [x] Create `QuoteManager` for tracking quotes (in-memory stub)
- [x] Integrate CDK for actual ecash minting (commit 944d0c1)
- [x] Create PAID quotes with payment type "ehash" on valid shares
- [x] Implement Sv2 Noise protocol handshake (commit 07fe949)
- [x] Implement Sv2 framing with StandardNoiseDecoder (commit 07fe949)
- [x] Add ehash-mint to ehash-dev orchestration (commit 0015cc2)
- [x] Serve standard Cashu HTTP API via cdk-axum

---

## Phase 3: JDC <> Mint E2E Flow ⏳ IN PROGRESS

**Goal**: Complete functional flow from SV1 miner through the full stack with validated e2e tests.

### Remaining Work

The ehash-mint is ready to receive `EhashShareReport` messages over Sv2 Noise. The remaining work is in the sv2-apps fork to make JDC send these messages:

1. **Add ehash-mint config to JDC**: `[ehash_mint]` section with address and port
2. **Create Sv2 client in JDC**: Connect to ehash-mint using Noise protocol (as initiator)
3. **Send EhashShareReport on valid shares**: Wire up JDC's share acceptance logic

### Test Scenarios
- [ ] SV1 miner connects with `hpub1...worker1` username
- [ ] Translator forwards hpub in upstream channel's `user_identity`
- [ ] JDC parses pubkey and stores channel mapping
- [ ] JDC sends `EhashShareReport` to mint on valid share
- [ ] Mint creates PAID quote for miner's pubkey
- [ ] Multi-miner scenario with distinct hpubs

### Tasks
- [ ] Add `ehash_mint_address` config to JDC (sv2-apps fork)
- [ ] Implement Sv2 Noise client in JDC to connect to mint
- [ ] Send EhashShareReport messages on valid shares
- [ ] E2E test: share submitted → quote created → verifiable by pubkey
- [ ] Add ehash-dev scenario for multi-miner testing
- [ ] Logging/metrics for pubkey association and quote creation
- [ ] Test block bonus multiplier on block-finding shares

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
- [ ] Pool sends `EhashShareReport` to mint on valid shares
- [ ] Block detection and `PayoutReceived` signaling to mint
- [ ] E2E test: miner -> pool -> mint quote creation -> keyset rotation on block

---

## Phase 6: NUT-28 Quote Discovery

**Goal**: Implement NUT-28 (third-party mint quotes) so miners can discover their unpaid quotes at the mint by pubkey.

**Reference**: https://github.com/cashubtc/nuts/pull/329

### NUT-28 Endpoint
```
POST /v1/mint/quote/{method}/pubkey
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

### Tasks
- [ ] Implement NUT-28 endpoint in ehash-mint
- [ ] BIP340 signature verification for quote lookup requests
- [ ] Filter quotes by pubkey, unit, state
- [ ] `ehash-cli quotes list` command for miners to discover their quotes
- [ ] E2E test: mine shares -> query quotes by pubkey -> redeem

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
