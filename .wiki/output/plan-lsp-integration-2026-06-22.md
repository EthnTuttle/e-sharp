---
title: "Plan: LSPS1/2 Liquidity Source Integration for ehash-mint"
type: plan
format: roadmap
sources:
  - wiki/concepts/ldk-node-lsps-integration.md
  - wiki/concepts/lsps-protocol-stack.md
  - wiki/concepts/zero-conf-jit-channel-mechanics.md
  - wiki/concepts/lsp-economics-and-fee-models.md
  - wiki/concepts/lsp-trust-privacy-tradeoffs.md
  - wiki/concepts/ldk-splicing-status.md
  - wiki/concepts/bolt12-vs-lnurl-receive-rails.md
  - wiki/topics/lightning-service-providers.md
  - raw/articles/2026-06-21-ldk-node-lsps-client-api.md
  - raw/articles/2026-06-21-lightning-liquidity-crate.md
generated: 2026-06-22
---

# Plan: LSPS1/2 Liquidity Source Integration for ehash-mint

> Generated from [e# repo wiki](.wiki/_index.md) (10 articles consulted)

## Executive Summary

Expose LDK Node's existing LSPS1/2 client capabilities through cdk-ldk-node and ehash-mint's config, enabling the mint to purchase inbound liquidity from any LSPS-compliant LSP. The integration is small (~50 lines in the cdk-ldk-node builder + config wiring) because `lightning-liquidity` is already in the dependency chain. LSPS1 (pre-purchase) is the primary protocol for scheduled pool payouts; LSPS2 (JIT) is an optional fallback for unexpected inbound.

## Architecture Decisions

### Decision 1: LSPS1 as primary, LSPS2 as optional supplement

**Context**: [ldk-node-lsps-integration](wiki/concepts/ldk-node-lsps-integration.md) documents that pool payouts are predictable/scheduled. [lsp-economics-and-fee-models](wiki/concepts/lsp-economics-and-fee-models.md) shows JIT fees of 10K sat on 500K payout = 2%, acceptable but unnecessary if pre-purchased.
**Options considered**:
- Option A: LSPS1 only — pre-purchase inbound capacity on a schedule
- Option B: LSPS2 only — JIT channel on first incoming payment
- Option C: Both — LSPS1 primary, LSPS2 fallback for unexpected inbound
**Decision**: Option C — configure both but default to LSPS1 as the operational path. LSPS2 is a safety net, not the primary liquidity strategy.
**Consequences**: Config supports both protocols. Operator explicitly invokes `request_channel()` for LSPS1; LSPS2 activates only if the mint generates invoices via `receive_via_jit_channel()` (e.g., when inbound is exhausted and a payment must be received immediately).

### Decision 2: Builder-time LSP configuration, runtime invocation

**Context**: [raw/articles/2026-06-21-ldk-node-lsps-client-api.md](raw/articles/2026-06-21-ldk-node-lsps-client-api.md) shows the LDK Node builder pattern — `set_liquidity_source_lsps1/2` must be called before `build()`. LSPS0 auto-discovery (protocol listing) runs at startup.
**Decision**: LSP peer info is config-file-driven (loaded at startup). Runtime operations (purchase, JIT receive) are triggered explicitly via CLI or HTTP endpoint.
**Consequences**: Changing LSP requires a mint restart (acceptable — LSP relationships are stable). Runtime operations are purely additive: if no LSPS operation is invoked, the node behaves exactly as today.

### Decision 3: Fork patch in cdk-ldk-node, track upstream

**Context**: The gap is in `forks/cdk/crates/cdk-ldk-node/src/lib.rs`. The e# project already maintains a CDK fork. The patch is small enough to upstream eventually.
**Decision**: Implement in the local CDK fork first. Open upstream PR once validated. The patch is additive (new methods, no breaking changes) so merge conflicts are unlikely.
**Consequences**: Works immediately in e#'s build. If upstream accepts, the fork patch can be dropped. If not, it's trivial to maintain.

### Decision 4: Expose channel purchase via mint HTTP API (for GUI/CLI)

**Context**: [plan-close-deployment-gaps-2026-06-16](output/plan-close-deployment-gaps-2026-06-16.md) Decision 3 establishes the pattern: GUI manages LN through mint HTTP endpoints, not direct LDK access.
**Decision**: Add `POST /v1/lsp/request-channel` and `GET /v1/lsp/order-status/{id}` endpoints to ehash-mint. The GUI and CLI invoke these.
**Consequences**: Consistent with existing architecture. LSP operations are auditable via the same HTTP logging. Remote GUI (via Iroh) can manage liquidity without direct LDK access.

## Implementation Phases

### Phase 1: cdk-ldk-node builder passthrough (effort: small, ~1 hour)

**Goal**: The CdkLdkNodeBuilder can configure LSPS1/2 liquidity sources, passing through to LDK Node's builder.

**Tasks**:
- [ ] Add `lsps1_lsp: Option<(PublicKey, SocketAddress, Option<String>)>` field to `CdkLdkNodeBuilder`
- [ ] Add `lsps2_lsp: Option<(PublicKey, SocketAddress, Option<String>)>` field to `CdkLdkNodeBuilder`
- [ ] Add `pub fn with_lsps1_liquidity_source(mut self, node_id: PublicKey, address: SocketAddress, token: Option<String>) -> Self`
- [ ] Add `pub fn with_lsps2_liquidity_source(mut self, node_id: PublicKey, address: SocketAddress, token: Option<String>) -> Self`
- [ ] In `build()`, before `ldk_builder.build()`: call `set_liquidity_source_lsps1/2` if configured
- [ ] Expose `node.lsps1_liquidity()` and `node.bolt11_payment().receive_via_jit_channel()` through the CDK node handle (may require exposing the inner `Node` reference or adding delegate methods)

**Dependencies**: None
**Validation**: Unit test — build a `CdkLdkNode` with LSPS1 configured, verify it starts without error (no real LSP connection needed for builder validation)
**Wiki grounding**: [ldk-node-lsps-integration](wiki/concepts/ldk-node-lsps-integration.md) §The Gap: cdk-ldk-node

### Phase 2: ehash-mint config + startup wiring (effort: small, ~1 hour)

**Goal**: ehash-mint's TOML config accepts LSP parameters and passes them to the CDK builder on startup.

**Tasks**:
- [ ] Add `[ldk.lsp]` section to `EhashMintConfig`:
  ```toml
  [ldk.lsp]
  enabled = false
  node_id = ""
  address = ""
  token = ""        # optional
  protocol = "lsps1"  # "lsps1" | "lsps2" | "both"
  ```
- [ ] Parse `LspConfig` struct from config file
- [ ] In mint startup, if `lsp.enabled`: call the new `with_lsps1_liquidity_source()` / `with_lsps2_liquidity_source()` on the CDK builder based on `protocol` field
- [ ] Log at startup: "LSP configured: {protocol} via {node_id}@{address}"
- [ ] Document config fields in the example config file

**Dependencies**: Phase 1
**Validation**: Start mint with `[ldk.lsp] enabled = true` and a valid Olympus/Blocktank node_id → logs confirm LSPS0 protocol discovery succeeds
**Wiki grounding**: [raw/articles/2026-06-21-ldk-node-lsps-client-api.md](raw/articles/2026-06-21-ldk-node-lsps-client-api.md) §Step 2: Add to ehash-mint config

### Phase 3: CLI commands for channel purchase (effort: small, ~1 hour)

**Goal**: Operator can purchase inbound liquidity and check order status from the command line.

**Tasks**:
- [ ] Add `ehash-cli lsp request-channel --amount <sats> [--client-balance <sats>] [--expiry-blocks <n>] [--announce]` command
- [ ] Add `ehash-cli lsp order-status --id <order_id>` command
- [ ] Add `ehash-cli lsp info` — display configured LSP, current inbound capacity, channel state
- [ ] Wire CLI commands to call the LDK Node LSPS1 runtime API:
  ```rust
  node.lsps1_liquidity().request_channel(amount, client_balance, expiry, announce)
  ```
- [ ] Print order status with payment instructions (LSP returns BOLT11/BOLT12/on-chain payment options)

**Dependencies**: Phase 2 (node must be running with LSP configured)
**Validation**: `ehash-cli lsp request-channel --amount 1000000` returns an order with payment options from the LSP. After paying, `order-status` shows channel opening.
**Wiki grounding**: [lsps-protocol-stack](wiki/concepts/lsps-protocol-stack.md) §LSPS1: Channel Purchase — flow is `get_info` → `create_order` → payment → channel opens

### Phase 4: HTTP API endpoints for GUI (effort: small, ~1 hour)

**Goal**: Hashboard GUI can trigger and monitor LSP channel purchases.

**Tasks**:
- [ ] Add `POST /v1/lsp/request-channel` endpoint:
  ```json
  {
    "lsp_balance_sat": 1000000,
    "client_balance_sat": 0,
    "channel_expiry_blocks": 4032,
    "announce_channel": false
  }
  ```
  Returns: `LSPS1OrderStatus` as JSON
- [ ] Add `GET /v1/lsp/order-status/{order_id}` endpoint
- [ ] Add `GET /v1/lsp/info` — returns configured LSP details, current channel state, inbound capacity
- [ ] Add LSP section to the Hashboard GUI's Lightning panel — "Request Inbound" button, order status display, inbound capacity gauge

**Dependencies**: Phase 3 (reuses same underlying logic)
**Validation**: GUI shows LSP info, can initiate a channel purchase, displays progress through `COMPLETED` state
**Wiki grounding**: [plan-close-deployment-gaps-2026-06-16](output/plan-close-deployment-gaps-2026-06-16.md) Decision 3

### Phase 5: LSPS2 JIT receive path (effort: small, ~30 min)

**Goal**: When inbound capacity is exhausted, the mint can receive via JIT channel as a fallback.

**Tasks**:
- [ ] Add `ehash-cli lsp receive-jit --amount <msat> --description <desc> [--max-fee <msat>]` command
- [ ] Wire to: `node.bolt11_payment().receive_via_jit_channel(amount, desc, expiry, max_fee)`
- [ ] Consider: should the LNURL callback auto-fall-back to JIT when normal `receive()` would fail due to no inbound? (Decision: NOT automatic — operator explicitly opts in per the earlier conversation that this is additive, not mandatory)

**Dependencies**: Phase 2 (LSPS2 must be configured at builder time)
**Validation**: With zero inbound capacity, `receive-jit` generates an invoice. Paying it opens a JIT channel and the mint receives funds.
**Wiki grounding**: [zero-conf-jit-channel-mechanics](wiki/concepts/zero-conf-jit-channel-mechanics.md) §JIT Channel Flow

### Phase 6: Monitoring and auto-purchase trigger (effort: medium, ~2 hours)

**Goal**: The mint proactively purchases inbound capacity when it drops below a configurable threshold.

**Tasks**:
- [ ] Add config:
  ```toml
  [ldk.lsp.auto_purchase]
  enabled = false
  min_inbound_sat = 500000     # trigger when inbound drops below this
  purchase_amount_sat = 2000000 # how much to request
  max_pending_orders = 1        # don't stack purchases
  ```
- [ ] Add periodic check (every 10 minutes): query channel inbound capacity, compare to threshold
- [ ] If below threshold and no pending LSPS1 order: auto-invoke `request_channel()`
- [ ] Log: "Auto-purchasing {amount} sat inbound from LSP (current inbound: {current} sat)"
- [ ] Add `GET /v1/lsp/auto-purchase-status` — last check time, current inbound, pending orders

**Dependencies**: Phase 3
**Validation**: Configure threshold at 1M sats. Drain channel below 1M. Within 10 minutes, mint auto-requests inbound from LSP.
**Wiki grounding**: [mint-liquidity-threshold-tuning](wiki/concepts/mint-liquidity-threshold-tuning.md) — analogous to ecash-pol epoch monitoring

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| LSP goes offline → no new inbound | [lsp-trust-privacy-tradeoffs](wiki/concepts/lsp-trust-privacy-tradeoffs.md) | Existing channels still work. Manual channel opens remain available. Consider multi-LSP config in future. |
| LSPS1 order paid but channel never opens | [lsps-protocol-stack](wiki/concepts/lsps-protocol-stack.md) §Trust model | "Client trusts LSP to deliver" — use reputable LSPs (Olympus/Blocktank). Log order status for dispute evidence. |
| Privacy: LSP sees all routed payments | [lsp-trust-privacy-tradeoffs](wiki/concepts/lsp-trust-privacy-tradeoffs.md) | Acceptable for mint (server already visible). Use private channels to minimize gossip exposure. |
| cdk-ldk-node upstream rejects patch | Analysis | Patch is purely additive — low rejection risk. Maintain in fork indefinitely if needed (trivial). |
| High on-chain fees make channel purchase expensive | [lsp-economics-and-fee-models](wiki/concepts/lsp-economics-and-fee-models.md) | Purchase during low-fee periods. LSPS1 `fee_total_sat` is known before commitment — operator can reject. |
| LDK Node API changes on upgrade | [ldk-splicing-status](wiki/concepts/ldk-splicing-status.md) | Pin LDK Node version. The LSPS API is stable (production-ready client). |

## Open Questions

- Which LSP to use initially? Olympus (Zeus) supports both LSPS1+2 and has a mainnet track record. Blocktank is LSPS1-only.
- What inbound capacity to start with? 1M–5M sats seems reasonable for initial pool payouts.
- Should auto-purchase (Phase 6) pay from on-chain wallet or existing LN balance? (LSP offers both options)
- Should we support multiple LSPs simultaneously for redundancy? (Future consideration — LDK Node currently allows only one LSPS1 and one LSPS2 source)
- How to handle LSPS1 lease expiry? (Re-purchase before expiry, or let the channel persist past lease — it remains open, just not guaranteed)

## Sources Consulted

- [ldk-node-lsps-integration](wiki/concepts/ldk-node-lsps-integration.md) — The ~50-line gap, builder API, LSPS1 recommendation for mint
- [lsps-protocol-stack](wiki/concepts/lsps-protocol-stack.md) — Full protocol architecture, LSPS0/1/2/5 specs, trust models
- [zero-conf-jit-channel-mechanics](wiki/concepts/zero-conf-jit-channel-mechanics.md) — JIT flow, HTLC interception, MPP, fee calculation
- [lsp-economics-and-fee-models](wiki/concepts/lsp-economics-and-fee-models.md) — Fee comparison (Phoenix/Zeus/LSPS2 generic), sustainability evidence
- [lsp-trust-privacy-tradeoffs](wiki/concepts/lsp-trust-privacy-tradeoffs.md) — Eight criticisms, mitigations, failure modes
- [ldk-splicing-status](wiki/concepts/ldk-splicing-status.md) — Medium-term alternative: dynamic channel resizing
- [bolt12-vs-lnurl-receive-rails](wiki/concepts/bolt12-vs-lnurl-receive-rails.md) — Current payment architecture (BOLT12 + LNURL dual rails)
- [lightning-service-providers](wiki/topics/lightning-service-providers.md) — Market landscape, competing approaches, relevance to e#
- [raw/articles/2026-06-21-ldk-node-lsps-client-api.md](raw/articles/2026-06-21-ldk-node-lsps-client-api.md) — Exact API signatures, integration test pattern, known mainnet LSPs
- [raw/articles/2026-06-21-lightning-liquidity-crate.md](raw/articles/2026-06-21-lightning-liquidity-crate.md) — LiquidityManager architecture, event-driven design
