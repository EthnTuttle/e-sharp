# ehash Roadmap

High-level project goals and status for the ehash mining protocol implementation.

## Current Status

### Completed
- [x] **ehash-core**: EhashPubkey type, bech32 "hpub" encoding, username parsing
- [x] **ehash-translator**: Passes hpub via `user_identity` to upstream
- [x] **ehash-jdc**: Parses hpub from `user_identity` on channel setup
- [x] **ehash-dev**: Test environment orchestration (bitcoind, pool, JDC, translator)
- [x] **ehash-tests**: Integration test framework with hpub flow tests
- [x] **Phase 1**: Simplified fork maintenance (removed TLV hooks, using user_identity)

---

## Development Track Overview

```
Phase 1 ─────┬──────> Phase 2 ──> Phase 3 ──> Phase 4 ──> Phase 6
             │                                    │
             └──────> Phase 5 ───────────────────┘
                    (worktree)                (merge)
```

- **Main track** (Phases 1→2→3→4→6): JDC/Translator flow, Mint, Keyset Lifecycle, NUT-28
- **Parallel track** (Phase 5): Pool support in separate worktree, merges after Phase 4

---

## Phase 1: Simplify Fork Maintenance ✅ COMPLETE

**Goal**: Remove custom TLV extension changes from sv2-apps fork. Leverage the existing SV2 `user_identity` field with hpub validation instead, reducing fork maintenance burden.

**Rationale**: The ehash pubkey can be transmitted via the standard `user_identity` field using format `hpub1...workername`. This eliminates the need for TLV extension hooks in the fork.

### Tasks
- [x] Back out `TlvProvider` trait from sv2-apps translator fork
- [x] Back out `TlvHandler` trait from sv2-apps jd-client fork
- [x] Update ehash-translator to pass hpub in `user_identity` field (no TLV injection)
- [x] Update ehash-jdc to parse/validate hpub from `user_identity` instead of TLV
- [x] Ensure translator does NOT aggregate upstream channels in ehash mode (1:1 downstream:upstream mapping so each miner's pubkey is preserved)
- [x] Add strict validation for `hpub1<bech32>.workername` format
- [x] Update ehash-dev test configurations
- [x] Update ehash-tests to verify new user_identity-based flow

**Commit**: `6f3830a` - refactor: simplify ehash to use user_identity instead of TLV extensions

---

## Phase 2: JDC <> Translator E2E Functional Flow

**Goal**: Complete functional ehash pubkey flow from SV1 miner through ehash-translator to ehash-jdc with validated e2e tests.

### Tasks
- [ ] E2E test: SV1 miner connects with `hpub1...worker1` username
- [ ] Verify ehash-translator forwards hpub in upstream channel's `user_identity`
- [ ] Verify ehash-jdc parses and stores channel_id -> EhashPubkey mapping
- [ ] Test non-aggregated upstream channels (each downstream miner gets own upstream channel)
- [ ] Add ehash-dev scenario for multi-miner with distinct hpubs
- [ ] Logging/metrics for pubkey association on channel setup

---

## Phase 3: Mint Integration & Share Validation Protocol

**Goal**: Add ehash mint thread alongside JDC/Pool. Define and implement the internal protocol for minting ehash on validated shares.

### Architecture
```
[Share Validation] ---(Sv2 wire protocol)---> [ehash-mint]
                                                   |
                                              (NUT-28 HTTP API)
                                                   |
                                              [Miner Wallet]
```

### Internal Protocol (Sv2-style async channel)
Messages sent from share validation to mint after each valid share:
- `share_hash`: Hash of the validated share
- `pubkey`: Miner's ehash pubkey (from channel mapping)
- `ehash_amount`: Calculated ehash reward for this share
- `share_difficulty`: Difficulty of the submitted share
- `network_difficulty`: Current network difficulty

### Tasks
- [ ] Create `ehash-mint` crate (wraps CDK with `cdk-axum`)
- [ ] Define Sv2-style message types for share -> mint communication
- [ ] Implement async channel between JDC share validation and mint thread
- [ ] Mint creates PAID quote locked to miner's pubkey on valid share
- [ ] Store quote with share_hash for auditability
- [ ] Add mint thread to ehash-dev orchestration
- [ ] E2E test: share submitted -> quote created -> verifiable by pubkey

### Reward Calculation (TBD)

The ehash reward for a share should reflect how "lucky" the share was relative to network difficulty. Key considerations:

- **Inputs**: `share_difficulty`, `network_difficulty`  
- **Output**: `ehash_amount` (sats or unit-less ehash tokens)
- **Behavior**: Shares closer to network difficulty receive more ehash
- **Edge case**: Share that finds a block (share_diff >= network_diff)

Potential approaches to explore:
- Linear: `ehash = base_amount * (share_diff / network_diff)`
- Logarithmic: Higher rewards for near-block shares
- Tiered: Fixed rewards at difficulty thresholds

Formula will be finalized during implementation with consideration for economic incentives and fairness.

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

Extend internal protocol with:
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
- [ ] `ehash-pool` crate: Parse hpub from `user_identity` in channel setup
- [ ] Store channel_id -> pubkey mapping in pool
- [ ] Pool <> Mint integration (same internal protocol as JDC)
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
- **Block Bonus**: Special reward multiplier for shares that find blocks
- **Metrics/Dashboard**: Pool operator visibility into ehash minting and keyset states
- **Keyset Analytics**: Historical data on ehash/sat ratios across keysets

---

## Testing Philosophy

Each phase includes ehash-dev e2e tests. The `ehash-dev` crate orchestrates:
- regtest bitcoind
- Template Provider
- JDS (Job Declarator Server)
- ehash-pool or upstream pool
- ehash-jdc
- ehash-translator
- ehash-mint (with LN node for JDC mode)
- Mock/real SV1 miners (mujina)

New features require corresponding test scenarios before being considered complete.
