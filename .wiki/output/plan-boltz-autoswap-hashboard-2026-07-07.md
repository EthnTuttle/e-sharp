---
title: "Plan: Integrate Boltz Manual Swaps into ehash-mint + Hashboard GUI"
type: plan
format: roadmap
sources:
  - wiki/concepts/boltz-exchange-liquidity-swaps.md
  - raw/articles/2026-07-07-boltz-ldk-node-integration-path.md
  - raw/articles/2026-07-07-boltz-sdk-integration-patterns.md
  - raw/articles/2026-07-07-boltz-swap-lifecycle-protocol.md
  - raw/articles/2026-07-07-boltz-security-model-trust-assumptions.md
  - output/plan-lsp-integration-2026-06-22.md
  - output/plan-gui-features-review-roadmap-2026-06-17.md
  - wiki/topics/ehash-gui-daemon-manager.md
  - wiki/concepts/mint-liquidity-threshold-tuning.md
generated: 2026-07-07
---

# Plan: Integrate Boltz Manual Swaps into ehash-mint + Hashboard GUI

> Generated from [e# repo wiki](.wiki/_index.md) (9 articles consulted)

## Executive Summary

Add operator-initiated Boltz swap controls to the ehash-mint (backend) and Hashboard GUI (frontend). The mint exposes `/v1/boltz/*` HTTP endpoints that wrap the `boltz-rust` crate for non-custodial atomic swaps; the Hashboard's existing Lightning > Liquidity tab gains a "Swap" section for manual reverse/submarine swap execution. No automated thresholds yet — this is the manual control surface that automated rebalancing will later build on.

## Architecture Decisions

### Decision 1: Swaps managed via mint HTTP endpoints (not direct from GUI)

**Context**: [plan-lsp-integration-2026-06-22](plan-lsp-integration-2026-06-22.md) Decision 4 establishes: "GUI manages LN through mint HTTP endpoints, not direct LDK access." The mint holds the LDK node, BDK wallet, and private keys needed for claim transactions.
**Options considered**:
- Option A: Mint endpoints — consistent, secure, keys stay in mint process
- Option B: Forge/Hashboard direct to Boltz API — breaks key custody pattern
- Option C: Hybrid (display from Boltz, execution via mint)
**Decision**: Option A — all swap logic lives in ehash-mint. Hashboard is pure UI.
**Consequences**: GUI has no access to private keys. Swap state is persisted in mint's database. Remote GUI (via Iroh tunnel) works identically to local.

### Decision 2: boltz-rust crate for swap primitives

**Context**: [boltz-ldk-node-integration-path](raw/articles/2026-07-07-boltz-ldk-node-integration-path.md) identifies `boltz-rust` (Bull Bitcoin, MIT) as the native Rust option. Alby Hub proves LDK+Boltz viability. Boltz warns against raw API usage.
**Options considered**:
- Option A: `boltz-rust` crate — native Rust, swap scripts + API client
- Option B: Run `boltzd` daemon alongside mint — battle-tested but Go dependency
- Option C: Custom REST client — risky (Boltz warns "fund loss")
**Decision**: Option A — `boltz-rust` as cargo dependency. Provides script construction, verification, and API client without FFI or process management.
**Consequences**: Adds ~5 transitive deps (bitcoin, elements, electrum-client). Must pin to a known-good rev. Test on testnet/regtest before mainnet.

### Decision 3: Manual-only swaps (no automated thresholds yet)

**Context**: User explicitly chose "manual only for now." The [boltz-client-autoswap](raw/articles/2026-07-07-boltz-client-autoswap-channel-management.md) architecture (threshold + budget + timer) is well-documented and can be layered on later.
**Decision**: Expose manual swap initiation via HTTP + GUI. Log swap history. No periodic monitoring, no automatic triggers.
**Consequences**: Simpler initial implementation (~500-600 LoC in mint). Operator decides when to rebalance by looking at the Liquidity tab's capacity bar. Autoswap becomes Phase 5 (future).

### Decision 4: Extend existing Lightning > Liquidity sub-tab

**Context**: [Hashboard already has](crates/ehash-gui/src/ui/lightning/liquidity.rs) a Liquidity sub-tab with capacity bars, per-channel liquidity, health warnings, and LSP quick-connect. Adding swap controls here is natural.
**Decision**: Add a "Boltz Swaps" collapsible section below the existing health warnings in `ui/lightning/liquidity.rs`.
**Consequences**: No new tabs or navigation. Operators find swap controls where they already look at liquidity state.

## Implementation Phases

### Phase 1: Add `boltz-rust` to ehash-mint (effort: small, ~1 hour)

**Goal**: ehash-mint can import boltz-rust and call the Boltz API.

**Tasks**:
- [ ] Add `boltz-rust` as git dependency in `crates/ehash-mint/Cargo.toml` (pin specific rev)
- [ ] Add `reqwest` if not already present (for Boltz REST calls — check if boltz-rust bundles its own)
- [ ] Create `crates/ehash-mint/src/boltz/mod.rs` module with `BoltzService` struct
- [ ] Implement `BoltzService::new(network: Network)` — selects mainnet/testnet Boltz API URL
- [ ] Add `[boltz]` section to mint config TOML:
  ```toml
  [boltz]
  enabled = false
  network = "mainnet"  # "mainnet" | "testnet"
  # Optional: preferred chain for claims (liquid vs bitcoin)
  claim_chain = "liquid"
  ```
- [ ] Verify compilation and basic API connectivity test (fetch pairs/fees)

**Dependencies**: None
**Validation**: `cargo build -p ehash-mint` succeeds. Unit test calls `GET /v2/swap/submarine` and parses response.
**Wiki grounding**: [boltz-sdk-integration-patterns](raw/articles/2026-07-07-boltz-sdk-integration-patterns.md) §boltz-rust

### Phase 2: Reverse swap backend (LN → Chain) (effort: medium, ~3 hours)

**Goal**: Mint can execute a reverse swap — drain outbound capacity, receive on-chain/Liquid BTC.

**Tasks**:
- [ ] Implement `BoltzService::create_reverse_swap(amount_sats: u64, claim_address: Option<String>) -> Result<ReverseSwapState>`
  - Generate 32-byte preimage + keypair
  - Call Boltz API `POST /v2/swap/reverse` with pubkey + preimage_hash
  - Verify returned redeem script matches expected HTLC construction
  - Store swap state (id, preimage, keypair, status) in SQLite
  - Return swap details (Boltz invoice to pay, expected claim amount)
- [ ] Implement `BoltzService::execute_reverse_swap_payment(swap_id: &str) -> Result<()>`
  - Retrieve stored preimage from DB
  - Pay Boltz's Lightning invoice via LDK Node: `bolt11_payment().send(&invoice, None)`
  - Update swap status to "invoice_paid"
- [ ] Implement `BoltzService::claim_reverse_swap(swap_id: &str) -> Result<Txid>`
  - Monitor lockup address via Electrum/Esplora (or poll Boltz status endpoint)
  - Construct claim transaction with preimage + keypair
  - Broadcast claim transaction
  - Update swap status to "claimed"
- [ ] Implement `BoltzService::get_swap_status(swap_id: &str) -> Result<SwapStatus>`
  - Query Boltz API + local DB for combined status
- [ ] Add SQLite migration: `boltz_swaps` table (id, type, status, amount, preimage_hash, created_at, updated_at, claim_txid)

**Dependencies**: Phase 1
**Validation**: Testnet reverse swap — create, pay invoice, confirm lockup, claim. End-to-end on Boltz testnet.
**Wiki grounding**: [boltz-ldk-node-integration-path](raw/articles/2026-07-07-boltz-ldk-node-integration-path.md) §Reverse Swap Flow

### Phase 3: Submarine swap backend (Chain → LN) (effort: medium, ~2 hours)

**Goal**: Mint can execute a submarine swap — send on-chain BTC, receive via Lightning (restore outbound capacity).

**Tasks**:
- [ ] Implement `BoltzService::create_submarine_swap(invoice: String) -> Result<SubmarineSwapState>`
  - Generate keypair for refund path
  - Call Boltz API `POST /v2/swap/submarine` with invoice + refund pubkey
  - Verify returned lockup address script
  - Store swap state in DB
  - Return lockup address + expected amount
- [ ] Implement `BoltzService::fund_submarine_swap(swap_id: &str) -> Result<Txid>`
  - Send BTC from LDK Node's BDK wallet to Boltz's lockup address
  - Update status to "funded"
- [ ] Implement `BoltzService::refund_submarine_swap(swap_id: &str) -> Result<Txid>`
  - If swap fails/expires: construct refund transaction after timelock
  - Broadcast refund
- [ ] Add swap status monitoring (background task polling Boltz status every 30s for active swaps)

**Dependencies**: Phase 1
**Validation**: Testnet submarine swap — create invoice, fund lockup, Boltz pays invoice, verify balance increase.
**Wiki grounding**: [boltz-swap-lifecycle-protocol](raw/articles/2026-07-07-boltz-swap-lifecycle-protocol.md) §Submarine Swaps

### Phase 4: Mint HTTP API endpoints (effort: small, ~1.5 hours)

**Goal**: Hashboard can manage swaps via mint's HTTP API.

**Tasks**:
- [ ] `GET /v1/boltz/info` — Boltz service status, current fees, supported pairs, swap limits
- [ ] `GET /v1/boltz/swaps` — list all swaps (with status, amount, type, timestamp)
- [ ] `POST /v1/boltz/swap/reverse` — initiate reverse swap:
  ```json
  {
    "amount_sats": 500000,
    "claim_chain": "liquid"  // "bitcoin" | "liquid"
  }
  ```
  Returns: `{ "swap_id", "invoice_to_pay", "expected_receive_sats", "status" }`
- [ ] `POST /v1/boltz/swap/reverse/{id}/pay` — execute LN payment for the swap
- [ ] `POST /v1/boltz/swap/submarine` — initiate submarine swap:
  ```json
  {
    "amount_sats": 500000
  }
  ```
  Returns: `{ "swap_id", "lockup_address", "expected_amount", "invoice", "status" }`
- [ ] `POST /v1/boltz/swap/submarine/{id}/fund` — send on-chain to fund the swap
- [ ] `GET /v1/boltz/swap/{id}` — get detailed swap status
- [ ] `POST /v1/boltz/swap/{id}/refund` — trigger manual refund (for failed swaps)

**Dependencies**: Phases 2 + 3
**Validation**: `curl` all endpoints against running testnet mint. Verify swap lifecycle via sequential API calls.
**Wiki grounding**: [plan-lsp-integration](output/plan-lsp-integration-2026-06-22.md) Decision 4 (same HTTP endpoint pattern)

### Phase 5: Hashboard GUI — Swap controls in Liquidity tab (effort: medium, ~3 hours)

**Goal**: Operator can initiate and monitor Boltz swaps from the Hashboard Lightning > Liquidity sub-tab.

**Tasks**:
- [ ] Add `WalletCommand` variants: `BoltzInfo`, `BoltzCreateReverse { amount_sats, claim_chain }`, `BoltzPayReverse { swap_id }`, `BoltzCreateSubmarine { amount_sats }`, `BoltzFundSubmarine { swap_id }`, `BoltzListSwaps`, `BoltzRefund { swap_id }`
- [ ] Add corresponding `Event` variants for Boltz results
- [ ] In `wallet/task.rs`: handle new commands by calling mint HTTP endpoints
- [ ] In `ui/lightning/liquidity.rs`: add "Boltz Swaps" collapsible section:
  - **Fee display**: Current Boltz fees for reverse/submarine (from `/v1/boltz/info`)
  - **Reverse swap form**: Amount input + "Drain to Liquid/Bitcoin" button
  - **Submarine swap form**: Amount input + "Restore Outbound" button
  - **Active swaps list**: Show in-flight swaps with status badges (created → funded → claimed)
  - **Swap history**: Last 10 completed swaps (collapsible)
  - **Refund button**: For failed/expired swaps
- [ ] Add swap status colors: green (completed), yellow (in-progress), red (failed/expired)
- [ ] Wire "Low inbound" health warning to suggest "Consider a reverse swap" tooltip

**Dependencies**: Phase 4
**Validation**: End-to-end in Hashboard: see liquidity bar showing low inbound → click "Drain to Liquid" → enter amount → confirm → see swap progress through completion → liquidity bar updates.
**Wiki grounding**: Existing `liquidity.rs` pattern (capacity bar + health warnings + action sections)

### Phase 6: Swap state persistence & recovery (effort: small, ~1 hour)

**Goal**: Swaps survive mint restarts and can be recovered.

**Tasks**:
- [ ] On mint startup: scan `boltz_swaps` table for `status = 'in_progress'`
- [ ] For each in-progress swap: resume monitoring (query Boltz status, attempt claim if lockup confirmed)
- [ ] Add `boltz_monitor` background task that runs every 30s checking active swaps
- [ ] Handle edge cases:
  - Swap paid but not claimed → attempt claim
  - Swap expired → mark as expired, offer refund
  - Swap lockup confirmed but claim failed → retry claim
- [ ] Add swap TTL warning in GUI (show time remaining before timeout)

**Dependencies**: Phase 2 + 3 (uses the same core logic)
**Validation**: Kill mint mid-swap → restart → swap resumes and completes.
**Wiki grounding**: [boltz-security-model-trust-assumptions](raw/articles/2026-07-07-boltz-security-model-trust-assumptions.md) §Failure Modes & Recovery

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Preimage leaked before claim → fund loss | [boltz-security-model](raw/articles/2026-07-07-boltz-security-model-trust-assumptions.md) | Preimage stored encrypted in DB, claim immediately on lockup confirmation |
| Script verification mismatch → wrong address | Same source | Reconstruct expected script locally, compare byte-for-byte before funding |
| Boltz API unavailable during active swap | Same source §Counterparty Risks | Script-path refund works regardless; monitor independently via Electrum |
| boltz-rust crate immaturity | Research findings | Pin rev, test on testnet, keep swap amounts conservative initially |
| High on-chain fees make claims expensive | [boltz-exchange-liquidity-swaps](wiki/concepts/boltz-exchange-liquidity-swaps.md) §Fee Structure | Default to Liquid claims (19 sat fees). Show estimated total cost before confirming. |
| Swap timeout expires before claim | [boltz-swap-lifecycle](raw/articles/2026-07-07-boltz-swap-lifecycle-protocol.md) | Monitor task checks every 30s. Alert if <1hr remaining. Cooperative refund (Taproot) available. |

## Open Questions

- Should the mint's BDK wallet hold a separate Liquid wallet for chain swap claims? (boltz-rust supports Liquid but adds `elements` dependency)
- What minimum swap amount to enforce? (Boltz minimums: 25k BTC, 1k Liquid)
- Should swap history be exposed to ehash-forge (miner wallet) or only Hashboard (operator)?
- When adding autoswap later (Phase 7+): should thresholds trigger based on keyset rotation timing (align with liquidity threshold) or independently?
- Testnet vs mainnet toggle: should this be per-swap or global config?

## Future: Automated Rebalancing (not in this plan)

When ready to automate, the architecture extends naturally:
1. Add `[boltz.autoswap]` config section (threshold, budget, interval — per [boltz-client-autoswap](raw/articles/2026-07-07-boltz-client-autoswap-channel-management.md))
2. `boltz_monitor` task already polls — add threshold check logic
3. When inbound < threshold: auto-initiate reverse swap within budget
4. GUI shows autoswap status, override controls, budget remaining
5. Integrate with keyset rotation timing: swap BEFORE rotation threshold to prevent liquidity-triggered rotations from being the only signal

## Sources Consulted

- [boltz-exchange-liquidity-swaps](wiki/concepts/boltz-exchange-liquidity-swaps.md) — Protocol overview, fee structure, LDK compatibility, SDK options
- [boltz-ldk-node-integration-path](raw/articles/2026-07-07-boltz-ldk-node-integration-path.md) — Proven integration (Alby Hub), required LDK primitives, ~500-800 LoC estimate
- [boltz-sdk-integration-patterns](raw/articles/2026-07-07-boltz-sdk-integration-patterns.md) — boltz-rust crate, gRPC proto, REST API
- [boltz-swap-lifecycle-protocol](raw/articles/2026-07-07-boltz-swap-lifecycle-protocol.md) — State machines, Taproot mechanics, renegotiation
- [boltz-security-model-trust-assumptions](raw/articles/2026-07-07-boltz-security-model-trust-assumptions.md) — Risks, production bugs, limitations
- [plan-lsp-integration-2026-06-22](output/plan-lsp-integration-2026-06-22.md) — Architectural precedent (mint HTTP endpoints, Decision 4)
- [plan-gui-features-review-2026-06-17](output/plan-gui-features-review-roadmap-2026-06-17.md) — Current Hashboard state, existing Lightning/Liquidity tab
- [ehash-gui-daemon-manager](wiki/topics/ehash-gui-daemon-manager.md) — GUI architecture
- [mint-liquidity-threshold-tuning](wiki/concepts/mint-liquidity-threshold-tuning.md) — Threshold semantics for future autoswap alignment
