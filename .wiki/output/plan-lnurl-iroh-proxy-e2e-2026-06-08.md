---
title: "Plan: LNURL Iroh Proxy + E2E Tests"
type: plan
format: roadmap
sources:
  - wiki/topics/ehash-lnurl-payment-receiving.md
  - wiki/concepts/lnurl-payments-implementation-rust.md
  - output/spec-iroh-unified-connectivity-2026-06-07.md
  - wiki/concepts/remote-connectivity-options.md
  - wiki/concepts/lightning-address-domain-and-https.md
  - wiki/concepts/ldk-node-payment-event-glue.md
  - wiki/concepts/reverse-proxy-and-network-exposure.md
  - wiki/concepts/lud-21-payment-verification.md
generated: 2026-06-08
---

# Plan: LNURL Iroh Proxy + E2E Tests

> Generated from [e# repo wiki](.wiki/_index.md) (8 articles consulted)

## Executive Summary

Build a standalone `ehash-lnurl-proxy` binary that runs on a VPS with public HTTPS, connects to the home mint's LDK node via Iroh (NAT-traversing), and proxies LNURL-pay invoice generation requests. This decouples the "always-online HTTPS" requirement from the miner's home network. Also add full-stack E2E tests validating the complete LNURL flow (query → callback → pay → verify).

## Architecture

```
┌─────────────────────────────────────┐
│            VPS (public IP)           │
│                                      │
│  Caddy (TLS) → ehash-lnurl-proxy    │
│  ln.virginiafreedom.tech:443         │
│                                      │
│  Serves:                             │
│  GET /.well-known/lnurlp/mint        │
│  GET /lnurlp/callback/mint?amount=   │
│  GET /lnurlp/verify/mint/{hash}      │
│                                      │
│  On callback → Iroh RPC to mint:     │
│  "generate_bolt11(amount, desc_hash)"│
└──────────────────┬───────────────────┘
                   │ Iroh QUIC (NAT-traversing)
                   │ Connects by mint's NodeId
                   │
┌──────────────────▼───────────────────┐
│         Home Miner (behind NAT)       │
│                                       │
│  ehash-mint (with Iroh endpoint)      │
│  - Accepts Iroh RPC connections       │
│  - generate_bolt11 → LDK node        │
│  - verify_payment → payment status    │
│  - No public IP needed                │
└───────────────────────────────────────┘
```

## Architecture Decisions

### Decision 1: Standalone ehash-lnurl-proxy binary

**Context**: [ehash-lnurl-payment-receiving](wiki/topics/ehash-lnurl-payment-receiving.md) notes "The operational dependency LNURL adds: an always-online HTTPS endpoint backed by a DNS name."
**Options**:
- A: Embed LNURL in the mint (requires port forwarding + domain at home)
- B: Standalone proxy on VPS, connects to mint via Iroh (no home exposure)
**Decision**: Option B — the proxy is a ~200-line binary. The mint stays unexposed. Iroh handles NAT traversal.
**Consequences**: Two binaries to deploy. VPS cost (~$5/mo). But eliminates the hardest operational requirement.

### Decision 2: Extend EhashMintService with invoice generation RPC

**Context**: [spec-iroh-unified-connectivity-2026-06-07](output/spec-iroh-unified-connectivity-2026-06-07.md) defines EhashMintService trait.
**Decision**: Add `generate_bolt11(amount_msat, metadata_hash) -> Bolt11Invoice` and `check_payment(payment_hash) -> PaymentStatus` to the trait.
**Consequences**: The proxy is just an HTTP frontend that calls these two RPCs.

### Decision 3: Full-stack E2E tests with real LDK

**Context**: Existing E2E tests in ehash-tests use DevEnvironment with real bitcoind + LND + miner.
**Decision**: Add `e2e_lnurl_pay.rs` using the same pattern. Marked `#[ignore]` (requires binaries).
**Consequences**: Complete confidence in the payment flow. Same test infra as other E2E tests.

## Implementation Phases

### Phase 1: Extend EhashMintService RPC (effort: small)

**Goal**: Add invoice generation and payment verification to the mint's Iroh RPC surface.

**Tasks**:
- [ ] Add to `EhashMintService` trait in `crates/ehash-iroh/src/services/mint.rs`:
  - `generate_bolt11(req: GenerateBolt11Request) -> Result<GenerateBolt11Response>`
  - `check_payment(payment_hash: String) -> Result<PaymentStatus>`
- [ ] Add types: `GenerateBolt11Request { amount_msat, metadata_hash_hex, expiry_secs }`, `GenerateBolt11Response { bolt11, payment_hash }`, `PaymentStatus { settled, preimage }`
- [ ] Implement in mint's `iroh_rpc.rs` MintRpcHandler (calls ldk_node.bolt11_payment().receive())

**Validation**: Unit test calling the handler directly
**Wiki grounding**: [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md)

### Phase 2: ehash-lnurl-proxy binary (effort: medium)

**Goal**: Standalone binary that serves Lightning Address over HTTPS, proxies to mint via Iroh.

**Tasks**:
- [ ] Create `crates/ehash-lnurl-proxy/` with Cargo.toml
- [ ] Dependencies: ehash-iroh, axum, tokio, serde, serde_json, sha2, hex, clap
- [ ] Config (TOML or CLI args): mint_node_id, domain, name, min_sendable, max_sendable, listen_addr
- [ ] On startup: create IrohClient, connect to mint's NodeId
- [ ] `GET /.well-known/lnurlp/{name}` — return LnurlPayResponse (same as embedded)
- [ ] `GET /lnurlp/callback/{name}?amount=<msat>` — compute metadata_hash, call mint RPC `generate_bolt11`, return invoice
- [ ] `GET /lnurlp/verify/{name}/{payment_hash}` — call mint RPC `check_payment`, return status
- [ ] Health endpoint: `GET /health` — checks Iroh connection to mint is alive
- [ ] Graceful reconnection: if Iroh connection drops, retry with exponential backoff

**Validation**: Start proxy + mint locally, curl the endpoints, verify invoice returned
**Wiki grounding**: [remote-connectivity-options](wiki/concepts/remote-connectivity-options.md), [lightning-address-domain-and-https](wiki/concepts/lightning-address-domain-and-https.md)

### Phase 3: E2E tests (effort: medium)

**Goal**: Full-stack test validating LNURL pay flow end-to-end.

**Tasks**:
- [ ] Create `crates/ehash-tests/tests/e2e_lnurl_pay.rs` (marked `#[ignore]`)
- [ ] Test setup: DevEnvironment with LDK + LND + full mining stack
- [ ] Test: `test_lnurl_pay_flow`:
  1. Start full stack
  2. Query `/.well-known/lnurlp/mint` on mint's HTTP port → parse LnurlPayResponse
  3. Call callback with amount=10000 (10 sats) → get BOLT11 invoice
  4. Pay invoice via LND in test env (use lncli or LND gRPC)
  5. Wait for payment event → verify keyset rotation triggered
  6. Call verify endpoint → confirm settled=true with preimage
- [ ] Test: `test_lnurl_pay_invalid_amount`:
  - Request with amount < min_sendable → expect error
  - Request with amount > max_sendable → expect error
- [ ] Test: `test_lnurl_proxy_via_iroh` (if proxy is built):
  1. Start mint with Iroh endpoint
  2. Start ehash-lnurl-proxy pointing at mint's NodeId
  3. Query proxy's LNURL endpoints → verify invoice comes back
  4. Pay the invoice → verify mint sees payment

**Validation**: `cargo test --ignored e2e_lnurl_pay`
**Wiki grounding**: Existing test patterns in `crates/ehash-tests/tests/e2e_melt_flow.rs`

### Phase 4: Deployment (effort: small)

**Goal**: Deploy ehash-lnurl-proxy on VPS with TLS.

**Tasks**:
- [ ] NixOS module for ehash-lnurl-proxy systemd service
- [ ] Caddy config: `ln.virginiafreedom.tech` → proxy to localhost:3080 (or wherever proxy listens)
- [ ] DNS: A record for `ln.virginiafreedom.tech` → VPS IP
- [ ] ACME: Let's Encrypt via DNS-01 (avoids rate limit issues during testing)
- [ ] Mint config: enable Iroh endpoint, note NodeId
- [ ] Proxy config: set mint_node_id, domain, listen address
- [ ] Monitoring: health check endpoint + uptime alert

**Validation**: `curl https://ln.virginiafreedom.tech/.well-known/lnurlp/mint` returns valid JSON
**Wiki grounding**: [lightning-address-domain-and-https](wiki/concepts/lightning-address-domain-and-https.md)

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Iroh connection between VPS↔home drops | [remote-connectivity-options](wiki/concepts/remote-connectivity-options.md) | Exponential backoff reconnection; Iroh relay as fallback |
| Latency on callback (Iroh hop adds RTT) | Architecture | Iroh direct P2P typically <50ms; relay ~100ms. Acceptable for LNURL (wallets wait 10-30s for invoice) |
| Proxy crash = Lightning Address offline | Deployment | systemd restart=always; uptime monitoring |
| VPS compromise → can't steal funds | Security | Proxy only generates invoices (read-only on mint). No keys, no tokens. Worst case: DoS. |

## Open Questions

- Should the proxy cache the PayResponse (static content) or regenerate each time?
- Should max_sendable be dynamic (query channel capacity via Iroh) or configured statically?
- Do we need rate limiting on the proxy to prevent invoice spam?

## Sources Consulted

- [ehash-lnurl-payment-receiving](wiki/topics/ehash-lnurl-payment-receiving.md) — LNURL architecture, HTTPS dependency identified
- [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md) — Invoice generation recipe
- [spec-iroh-unified-connectivity-2026-06-07](output/spec-iroh-unified-connectivity-2026-06-07.md) — EhashMintService trait, Iroh client/endpoint
- [remote-connectivity-options](wiki/concepts/remote-connectivity-options.md) — NAT traversal, reconnection
- [lightning-address-domain-and-https](wiki/concepts/lightning-address-domain-and-https.md) — Caddy/ACME deployment
- [ldk-node-payment-event-glue](wiki/concepts/ldk-node-payment-event-glue.md) — Payment event unification
- [reverse-proxy-and-network-exposure](wiki/concepts/reverse-proxy-and-network-exposure.md) — TLS termination
- [lud-21-payment-verification](wiki/concepts/lud-21-payment-verification.md) — Verify endpoint
