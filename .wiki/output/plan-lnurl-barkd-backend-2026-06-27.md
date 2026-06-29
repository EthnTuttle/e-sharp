---
title: "Plan: LNURL-pay endpoint backed by barkd Lightning receives"
type: plan
format: roadmap
sources:
  - wiki/topics/ehash-lnurl-payment-receiving.md
  - wiki/concepts/bark-melt-integration.md
  - wiki/concepts/ark-lightning-interop.md
  - wiki/concepts/lnurl-payments-implementation-rust.md
  - wiki/concepts/ldk-node-payment-event-glue.md
  - wiki/concepts/mint-liquidity-threshold-tuning.md
  - wiki/concepts/lightning-address-domain-and-https.md
  - output/plan-lnurl-ehash-mint-2026-06-08.md
  - output/plan-lnurl-iroh-proxy-e2e-2026-06-08.md
  - raw/articles/2026-06-27-bark-second-tech-overview.md
  - raw/articles/2026-06-27-bark-rust-crates-integration.md
  - raw/articles/2026-06-27-cdk-bark-cashu-ark-integration.md
generated: 2026-06-27
---

# Plan: LNURL-pay endpoint backed by barkd Lightning receives

> Generated from [e# repo wiki](.wiki/_index.md) (12 articles consulted)

## Executive Summary

Replace the existing LDK-based invoice generation in the LNURL-pay endpoint with barkd's `POST /api/v1/lightning/receives/invoice` so incoming pool payouts from Braiins arrive as VTXOs in the mint's Ark wallet on ark.second.tech. The existing axum LNURL handler (`crates/ehash-mint/src/http/lnurl.rs`) stays largely intact — only the invoice-generation backend and payment-confirmation mechanism change. Keyset lifecycle's `PayoutTrigger::LnPayment` fires when barkd's WebSocket notification confirms settlement. LDK remains as a parallel melt-payout rail (paying BOLT11 invoices to miners) but is no longer needed for *receiving* pool payouts.

## Architecture

```
┌─────────────────────────────────────────────────────────────────────────┐
│ VPS: ehash-lnurl-proxy (unchanged)                                       │
│ ln.virginiafreedom.tech — /.well-known/lnurlp/mint                       │
│                                                                          │
│ On callback → Iroh RPC → ehash-mint                                      │
└──────────────────────────────────┬───────────────────────────────────────┘
                                   │ Iroh QUIC
┌──────────────────────────────────▼───────────────────────────────────────┐
│ Home: ehash-mint                                                          │
│                                                                          │
│ LNURL callback handler:                                                   │
│   1. Build metadata, compute description_hash (LUD-06)                    │
│   2. POST barkd /api/v1/lightning/receives/invoice {amount_sat, desc}     │
│   3. Return BOLT11 to caller                                              │
│                                                                          │
│ Payment confirmation loop:                                                │
│   WS: barkd /api/v1/notifications/ws → payment settled event             │
│   → PayoutTrigger::LnPayment → keyset ISSUING → MELTING                  │
│                                                                          │
│ Melt rails (miner payout):                                                │
│   a) Ark: cdk-bark-payment-processor → barkd /api/v1/wallet/send (0%)    │
│   b) BOLT11: LDK node (existing) — for miners not on Ark                  │
└───────────────────────────────────────────────────────────────────────────┘
```

## Architecture Decisions

### Decision 1: barkd REST API for invoice generation (not bark-wallet crate)

**Context**: [bark-rust-crates-integration](raw/articles/2026-06-27-bark-rust-crates-integration.md) documents two paths — embed bark-wallet or call barkd as a sidecar. The existing LNURL handler in `lnurl.rs:230-243` calls `node.bolt11_payment().receive(amount, &description, 3600)`.
**Options**:
- A: Embed bark-wallet directly (link the crate, manage wallet in-process)
- B: Run barkd as sidecar daemon, call its REST API
**Decision**: Option B — barkd as sidecar. Same pattern as bitcoind today. Reasons:
  - barkd handles VTXO refresh, WebSocket events, crash-safe Lightning sends — operational complexity stays external
  - bark-wallet v0.2.5 deps (rust-bitcoin 0.32.7, secp256k1 0.32.0-beta.2) may conflict with ehash-mint's pinned versions
  - REST client is ~50 LOC (reqwest POST + deserialize), far less coupling than embedding 20k LOC of bark-wallet
**Consequences**: New operational dependency (barkd process alongside ehash-mint). Same trust model as LDK node process today.

### Decision 2: description_hash handling via barkd

**Context**: LNURL-pay LUD-06 requires the BOLT11 invoice to carry a `description_hash` binding to the metadata JSON. The [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md) article's core recipe uses `Bolt11InvoiceDescription::Hash(...)` on LDK's API. barkd's `POST /api/v1/lightning/receives/invoice` exposes `description` (plaintext) — description_hash support needs verification.
**Options**:
- A: barkd supports description_hash natively → pass the metadata hash directly
- B: barkd only takes plaintext → pass raw metadata as description (non-compliant with LUD-06)
- C: Keep LDK for invoice generation, route to barkd for funding (hybrid)
**Decision**: Verify barkd API first (Stage 3 gap research result). If barkd supports description_hash, use Option A. If not, use Option C (LDK generates invoice, barkd provides the balance — but then the inbound goes to LDK, not barkd). **Fallback: Option C preserves existing working code** with barkd as melt-only rail.
**Consequences**: If Option A works, the architecture is clean — single flow through barkd. If fallback to C, the plan simplifies to "keep existing LNURL + add barkd melt" (most of this plan's Phase 2-3 becomes unnecessary).

### Decision 3: barkd WebSocket for payment confirmation (not polling)

**Context**: [bark-second-tech-overview](raw/articles/2026-06-27-bark-second-tech-overview.md) documents `GET /api/v1/notifications/ws` — WebSocket event stream. The current code uses LDK's `Event::PaymentReceived` broadcast.
**Options**:
- A: WebSocket subscription to barkd for real-time notifications
- B: Poll `GET /api/v1/wallet/balance` or payment status endpoint on interval
**Decision**: Option A — WebSocket. Lower latency (instant notification), no polling overhead, matches the event-driven pattern already used with LDK.
**Consequences**: Need a persistent WebSocket connection manager with reconnection logic. Simpler than LDK's event model since it's just a WS client.

### Decision 4: Keep LDK as parallel melt-payout rail

**Context**: [ark-lightning-interop](wiki/concepts/ark-lightning-interop.md) shows Bark can route BOLT11 payments from Ark balance (0.2-0.5% fee), but LDK has zero routing fee for direct-channel payments to miners. [bark-melt-integration](wiki/concepts/bark-melt-integration.md) recommends hybrid: both rails.
**Options**:
- A: Remove LDK entirely, all payouts go through barkd (Ark for same-ASP, LN gateway for BOLT11)
- B: Keep LDK for BOLT11 melt payouts, add barkd for Ark melt payouts
- C: Keep LDK for both receiving AND melting, barkd for Ark melt only
**Decision**: Option B — LDK stays for BOLT11 melt payouts (miners who use normal Lightning wallets). barkd handles *receiving* from pools (this plan) and *melt to Ark addresses* (existing bark-melt-integration path). Rationale: LDK channels to miners have zero routing fee vs 0.2-0.5% through ASP gateway. Don't pay extra fees when you already have the channel.
**Consequences**: Two Lightning nodes in the stack (LDK for outbound melts, barkd for inbound receives). Operationally heavier but economically rational. Can drop LDK later once all miners migrate to Ark wallets.

### Decision 5: Payout trigger fires on barkd Lightning receive settlement

**Context**: [ldk-node-payment-event-glue](wiki/concepts/ldk-node-payment-event-glue.md) documents the existing `PayoutTrigger::LnPayment { payment_hash, amount_sats }` fired when LDK sees `Event::PaymentReceived`. [mint-liquidity-threshold-tuning](wiki/concepts/mint-liquidity-threshold-tuning.md) documents threshold sizing at ~1M sats.
**Decision**: The barkd WS event handler fires the same `PayoutTrigger::LnPayment` variant when a Lightning receive settles. The threshold check (`amount_sats >= ln_liquidity_threshold_sats`) remains unchanged.
**Consequences**: Keyset lifecycle state machine is unmodified. Only the *source* of the trigger event changes (barkd WS instead of LDK event broadcast).

## Implementation Phases

### Phase 1: barkd REST client module (effort: small)

**Goal**: A thin Rust HTTP client for the barkd API endpoints needed.

**Tasks**:
- [ ] Create `crates/ehash-mint/src/barkd/mod.rs` — barkd REST client
- [ ] Implement `BarkdClient::new(base_url, auth_token)` with reqwest
- [ ] Implement `generate_invoice(amount_sat, description) -> Result<Bolt11Invoice>` calling `POST /api/v1/lightning/receives/invoice`
- [ ] Implement `get_balance() -> Result<BalanceResponse>` calling `GET /api/v1/wallet/balance`
- [ ] Implement `check_payment_status(payment_id) -> Result<PaymentStatus>` for the verify endpoint
- [ ] Add barkd config section to `Settings`: `barkd.url`, `barkd.auth_token`, `barkd.enabled`
- [ ] Verify whether barkd's invoice endpoint supports `description_hash` parameter (critical for LUD-06 compliance)

**Dependencies**: barkd running on same host or LAN
**Validation**: Unit test calling a mock barkd server returns expected invoice
**Wiki grounding**: [bark-rust-crates-integration](raw/articles/2026-06-27-bark-rust-crates-integration.md)

### Phase 2: Swap LNURL invoice backend to barkd (effort: medium)

**Goal**: `GET /lnurlp/callback/mint?amount=<msat>` generates invoices via barkd instead of LDK.

**Tasks**:
- [ ] Add `BarkdClient` to `LnurlState` (alongside existing `ldk_node: Arc<CdkLdkNode>`)
- [ ] In `get_lnurlp_callback()`, replace the LDK `bolt11_payment().receive(...)` call with `barkd_client.generate_invoice(amount_sat, metadata_or_hash)`
- [ ] If barkd doesn't support description_hash: implement fallback — keep LDK for invoice generation, add a `funding_backend: enum { Ldk, Barkd }` config toggle
- [ ] Update the `InvoiceMeta` side-table to store barkd's payment identifier (may differ from LDK's PaymentId format)
- [ ] Update `get_lnurlp_verify()` to check payment status via barkd API instead of (or alongside) LDK
- [ ] Ensure the proxy crate (`ehash-lnurl-proxy`) still works — its Iroh RPC calls the mint's `generate_bolt11` method, which now delegates to barkd

**Dependencies**: Phase 1
**Validation**: `curl /.well-known/lnurlp/mint` returns valid PayResponse; callback returns a BOLT11 invoice generated by barkd; pay it via any wallet → barkd balance increases
**Wiki grounding**: [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md), existing `lnurl.rs:220-243`

### Phase 3: barkd WebSocket payment confirmation (effort: medium)

**Goal**: Detect when barkd receives a Lightning payment and fire the keyset lifecycle trigger.

**Tasks**:
- [ ] Implement `BarkdWsClient` in `crates/ehash-mint/src/barkd/ws.rs` — connects to `GET /api/v1/notifications/ws`
- [ ] Parse WebSocket events for Lightning receive settlement (identify the event schema from barkd docs)
- [ ] On settlement event: extract payment_hash and amount_sats
- [ ] Look up payment_hash in the LNURL `InvoiceMeta` side-table to confirm it's an LNURL-originated invoice
- [ ] Fire `PayoutTrigger::LnPayment { payment_hash, amount_sats }` through the existing `KeysetLifecycleManager::trigger_payout()` path
- [ ] Add reconnection logic: exponential backoff on WS disconnect, health check on reconnect
- [ ] Add configuration: `barkd.ws_reconnect_interval_secs`

**Dependencies**: Phase 2 (need invoices being generated via barkd to test settlement flow)
**Validation**: E2E: generate LNURL invoice → pay it → barkd WS event fires → keyset transitions ISSUING → MELTING
**Wiki grounding**: [ldk-node-payment-event-glue](wiki/concepts/ldk-node-payment-event-glue.md), [mint-liquidity-threshold-tuning](wiki/concepts/mint-liquidity-threshold-tuning.md)

### Phase 4: barkd operational integration (effort: medium)

**Goal**: barkd runs reliably alongside ehash-mint with proper lifecycle management.

**Tasks**:
- [ ] Add barkd systemd unit to the NixOS module (similar to existing LDK node management)
- [ ] Configure barkd: `ark_server = "https://ark.second.tech"`, `chain_source.esplora = "https://mempool.second.tech/api"`, network = mainnet
- [ ] Create barkd wallet on first run (`POST /api/v1/wallet/create`)
- [ ] Add VTXO refresh cron/timer: call `POST /api/v1/wallet/refresh/all` every 7 days (free if within 2 days of 30-day expiry)
- [ ] Add balance monitoring: alert if spendable_sat drops below threshold or refresh fails
- [ ] Add barkd to the GUI daemon manager's supervised process list
- [ ] Document backup: barkd mnemonic + SQLite database (mnemonic alone insufficient per [bark-rust-crates-integration])
- [ ] Add health check: startup blocks until barkd reports synced wallet

**Dependencies**: Phase 1 (needs REST client for health checks and wallet creation)
**Validation**: `systemctl status ehash-barkd` shows running; `curl barkd:3000/api/v1/wallet/balance` returns valid JSON; refresh timer fires without error
**Wiki grounding**: [bark-melt-integration](wiki/concepts/bark-melt-integration.md) operational requirements

### Phase 5: Threshold detection and dual-trigger support (effort: small)

**Goal**: The threshold check works correctly with barkd-sourced payments and the keyset lifecycle handles both LDK and barkd triggers.

**Tasks**:
- [ ] Verify that `KeysetLifecycleConfig::ln_liquidity_threshold_sats` applies correctly to barkd-sourced triggers (same PayoutTrigger::LnPayment variant — should work unchanged)
- [ ] Add a `trigger_source: enum { Ldk, Barkd }` field to `InvoiceMeta` for audit trail
- [ ] Keep existing LDK event handler alive (for BOLT12/OCEAN inbound payments) — both event sources can fire PayoutTrigger
- [ ] Add logging: distinguish "barkd LN receive settled" from "LDK BOLT12 received" in rotation trigger logs
- [ ] Update the management API (`/v1/lnurl/status`) to report which backend generated which invoices

**Dependencies**: Phase 3 + existing keyset lifecycle code
**Validation**: Both a barkd LN receive and an LDK BOLT12 payment each independently trigger keyset rotation
**Wiki grounding**: [mint-liquidity-threshold-tuning](wiki/concepts/mint-liquidity-threshold-tuning.md)

### Phase 6: E2E testing and melt rail verification (effort: medium)

**Goal**: Full end-to-end test of LNURL → barkd → keyset rotation → melt to Ark address.

**Tasks**:
- [ ] Add `e2e_lnurl_barkd.rs` to `ehash-tests/tests/`
- [ ] Test flow: LNURL query → callback → pay invoice → barkd WS confirms → keyset rotates → miner melts to ark1... address via cdk-bark-payment-processor → VTXO received
- [ ] Test fallback: miner melts to BOLT11 → LDK pays → preimage returned
- [ ] Test threshold: payment below threshold does NOT trigger rotation; payment at/above threshold DOES
- [ ] Test verify endpoint: `/lnurlp/verify/mint/{hash}` returns settled=true after barkd confirms
- [ ] Regression: existing BOLT12 offer (OCEAN) still triggers rotation via LDK path

**Dependencies**: All previous phases + test barkd instance (signet or regtest)
**Validation**: `cargo test --ignored e2e_lnurl_barkd` passes all assertions
**Wiki grounding**: [ark-lightning-interop](wiki/concepts/ark-lightning-interop.md)

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| barkd doesn't support description_hash on invoice endpoint | [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md) | Fallback: keep LDK for invoice generation; barkd only for melt payout rail |
| barkd process crash loses pending invoices | [bark-melt-integration](wiki/concepts/bark-melt-integration.md) | SQLite persistence + restart recovery; invoices tracked in ehash-mint's side-table independently |
| ASP (ark.second.tech) goes offline | [ark-protocol-and-vtxos](wiki/concepts/ark-protocol-and-vtxos.md) | LDK remains as fallback receive path; can hot-swap `funding_backend` config |
| VTXO expiry missed → funds lost | [bark-melt-integration](wiki/concepts/bark-melt-integration.md) | Aggressive refresh timer (every 7 days); alert if refresh call fails; barkd auto-refreshes within safety margin |
| Bark mainnet immaturity (launched 2026-06-09, 18 days ago) | [bark-melt-integration](wiki/concepts/bark-melt-integration.md) timing recommendation | Start on signet; keep LDK as primary receive rail until confidence builds; barkd is opt-in via config flag |
| Two Lightning nodes increases operational burden | Architecture Decision 4 | Consolidate to barkd-only once miners migrate to Ark wallets; LDK removal is future phase |
| WebSocket disconnect during payment settlement | Phase 3 | Reconnect with backoff; on reconnect, poll recent payments to catch missed events |

## Open Questions

1. **Does barkd's `POST /api/v1/lightning/receives/invoice` support a `description_hash` parameter?** This is the critical blocker — without it, the plan falls back to Option C (LDK for invoices, barkd for melts only). Need to verify against barkd OpenAPI spec or test empirically.
2. **What is barkd's WebSocket event schema for Lightning receive settlement?** The notification format determines how Phase 3 parses events.
3. **Should the mint's Ark wallet use mainnet (ark.second.tech) immediately or start on signet?** Bark has been mainnet for 18 days; operational confidence is still building.
4. **Board funding**: How does the mint's barkd wallet get initial Ark balance? On-chain deposit via `POST /api/v1/boards/board-all` — but from which source? (LDK on-chain wallet? Separate funding TX?)
5. **Same-ASP constraint**: Should we require miners to also use ark.second.tech for 0% arkoor melts, or support any ASP (which forces Lightning gateway routing at 0.2-0.5%)?

## Sources Consulted

- [ehash-lnurl-payment-receiving](wiki/topics/ehash-lnurl-payment-receiving.md) — master LNURL playbook; this plan extends it with barkd backend
- [bark-melt-integration](wiki/concepts/bark-melt-integration.md) — CDK integration architecture, barkd API, operational requirements
- [ark-lightning-interop](wiki/concepts/ark-lightning-interop.md) — Ark↔Lightning bridging; why both rails needed
- [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md) — existing LDK-based recipe being replaced
- [ldk-node-payment-event-glue](wiki/concepts/ldk-node-payment-event-glue.md) — current event-driven trigger architecture
- [mint-liquidity-threshold-tuning](wiki/concepts/mint-liquidity-threshold-tuning.md) — threshold mechanics unchanged
- [plan-lnurl-ehash-mint-2026-06-08](output/plan-lnurl-ehash-mint-2026-06-08.md) — prior plan (LDK-based); this plan supersedes for receiving
- [plan-lnurl-iroh-proxy-e2e-2026-06-08](output/plan-lnurl-iroh-proxy-e2e-2026-06-08.md) — VPS proxy architecture; unchanged, still needed
- [bark-second-tech-overview](raw/articles/2026-06-27-bark-second-tech-overview.md) — barkd API endpoints and operational details
- [bark-rust-crates-integration](raw/articles/2026-06-27-bark-rust-crates-integration.md) — REST vs embedded integration decision
- [cdk-bark-cashu-ark-integration](raw/articles/2026-06-27-cdk-bark-cashu-ark-integration.md) — CDK payment method extension points
- [ark-protocol-and-vtxos](wiki/concepts/ark-protocol-and-vtxos.md) — protocol fundamentals, expiry model
