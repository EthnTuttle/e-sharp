---
title: "Plan: LNURL for the ehash mint"
type: plan
format: roadmap
sources:
  - wiki/topics/ehash-lnurl-payment-receiving.md
  - wiki/concepts/lnurl-payments-implementation-rust.md
  - wiki/concepts/lnurl-pay-spec.md
  - wiki/concepts/lightning-address.md
  - wiki/concepts/lnurl-extensions-and-pitfalls.md
  - wiki/concepts/lud-21-payment-verification.md
  - wiki/concepts/ldk-node-payment-event-glue.md
  - wiki/concepts/lightning-address-domain-and-https.md
  - wiki/concepts/reverse-proxy-and-network-exposure.md
  - wiki/concepts/mint-liquidity-threshold-tuning.md
generated: 2026-06-08
---

# Plan: LNURL for the ehash mint

> Generated from [e# repo wiki](.wiki/_index.md) (10 articles consulted)

## Executive Summary

Add a Lightning Address (`mint@<domain>`) to ehash-mint via LNURL-pay (LUD-06 + LUD-16), enabling Braiins Pool payouts alongside the existing BOLT12 offer that covers OCEAN. The implementation is a thin axum HTTP layer calling the already-embedded LDK node's `Bolt11Payment::receive()` with proper `description_hash` binding. Includes LUD-09/12/21 extensions and NixOS/Caddy deployment.

## Architecture Decisions

### Decision 1: Direct LDK node, not Cashu mint-quote API

**Context**: [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md) documents that CDK's mint-quote API does not let the caller set `description_hash`, which LNURL-pay compliance requires.
**Decision**: LNURL endpoints reach into the embedded LDK node directly via `Bolt11Payment::receive()` with `Bolt11InvoiceDescription::Hash`.
**Consequences**: Invoice generation bypasses the Cashu quote flow. Incoming payments still fire the same `Event::PaymentReceived` that the BOLT12 path uses.

### Decision 2: Same HTTP server, not a separate binary

**Context**: The mint already runs an axum HTTP server for the Cashu API. [reverse-proxy-and-network-exposure](wiki/concepts/reverse-proxy-and-network-exposure.md) documents the single Caddy reverse proxy layer.
**Decision**: Add LNURL routes alongside existing Cashu routes on the same listener.
**Consequences**: No new process to manage. Same TLS termination. CORS headers on the new paths.

### Decision 3: Full extensions (LUD-09/12/21) from day one

**Context**: [lnurl-extensions-and-pitfalls](wiki/concepts/lnurl-extensions-and-pitfalls.md) shows LUD-12 and LUD-09 are cheap to add and Braiins uses the comment field.
**Decision**: Implement LUD-12 (commentAllowed), LUD-09 (successAction.message), and LUD-21 (verify URL). Defer LUD-18 (payerData).
**Consequences**: Braiins can attach payout cycle metadata. Wallets can verify settlement.

## Implementation Phases

### Phase 1: LNURL-pay core endpoints (effort: medium)

**Goal**: Serve a working Lightning Address that generates valid BOLT11 invoices.

**Tasks**:
- [ ] Add `lnurl-rs` dependency to ehash-mint Cargo.toml
- [ ] Add LNURL config to mint config: `lnurl_name`, `lnurl_domain`, `lnurl_min_sendable`, `lnurl_max_sendable`
- [ ] Implement `GET /.well-known/lnurlp/{name}` route — return LUD-06 PayResponse with LUD-16 metadata `["text/identifier","{name}@{domain}"]`
- [ ] Implement `GET /lnurlp/callback/{name}?amount=<msat>` route — generate BOLT11 via `node.bolt11_payment().receive(amount, &Hash(metadata_hash), expiry)`
- [ ] Add `commentAllowed: 200` to PayResponse (LUD-12)
- [ ] Return `successAction: { tag: "message", message: "Payment received" }` in callback response (LUD-09)
- [ ] Add CORS headers to both endpoints

**Dependencies**: Existing cdk-ldk-node handle (already available as `Bolt12State`)
**Validation**: `curl https://domain/.well-known/lnurlp/mint` returns valid JSON; paying via Phoenix/Alby produces a settled invoice
**Wiki grounding**: [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md)

### Phase 2: Payment event glue (effort: small)

**Goal**: Wire incoming LNURL-originated BOLT11 payments into the keyset rotation trigger.

**Tasks**:
- [ ] Add `HashMap<PaymentHash, LnurlInvoiceMeta>` tracking table for generated invoices
- [ ] On `Event::PaymentReceived` with matching `PaymentHash`, fire the same rotation trigger as BOLT12
- [ ] Clean up stale entries (expired invoices) periodically

**Dependencies**: Phase 1 (need invoice generation to produce PaymentHash entries)
**Validation**: E2E test: generate LNURL invoice → pay it → verify keyset rotation triggers
**Wiki grounding**: [ldk-node-payment-event-glue](wiki/concepts/ldk-node-payment-event-glue.md)

### Phase 3: LUD-21 payment verification (effort: small)

**Goal**: Let wallets and pool operators verify payment settlement.

**Tasks**:
- [ ] Implement `GET /lnurlp/verify/{desc_hash}/{pay_hash}` endpoint
- [ ] Return `{ settled: bool, preimage: Option<String> }` with desc_hash binding check
- [ ] Add `verify` URL to PayResponse metadata

**Dependencies**: Phase 1
**Validation**: After payment, verify URL returns `settled: true` with preimage
**Wiki grounding**: [lud-21-payment-verification](wiki/concepts/lud-21-payment-verification.md)

### Phase 4: Deployment — domain, TLS, reverse proxy (effort: medium)

**Goal**: ehash-mint's LNURL endpoints reachable at `https://<domain>/.well-known/lnurlp/mint`.

**Tasks**:
- [ ] Register domain (or configure subdomain)
- [ ] Add Caddy reverse proxy config: TLS termination (Let's Encrypt ACME), proxy to mint HTTP port
- [ ] Add `handle_path /.well-known/lnurlp/*` and `/lnurlp/*` routes in Caddy
- [ ] Use DNS-01 for initial cert (avoids 5-duplicate-certs/7-days lockout with HTTP-01 during testing)
- [ ] Add NixOS module for Caddy service + ACME + systemd timer for cert renewal
- [ ] Configure firewall: allow 443 inbound

**Dependencies**: Phase 1 (endpoints must exist to proxy to)
**Validation**: `curl -I https://<domain>/.well-known/lnurlp/mint` returns 200 with valid TLS
**Wiki grounding**: [lightning-address-domain-and-https](wiki/concepts/lightning-address-domain-and-https.md)

### Phase 5: E2E testing (effort: small)

**Goal**: Automated test covering the full LNURL flow.

**Tasks**:
- [ ] Add `e2e_lnurl_pay.rs` to ehash-tests
- [ ] Test: start full stack → query `.well-known/lnurlp` → parse PayResponse → call callback with amount → verify BOLT11 invoice returned → pay invoice (via LND in test env) → verify keyset rotation fires
- [ ] Test: LUD-21 verify endpoint returns settled=true after payment

**Dependencies**: Phase 2 + test environment with LND
**Validation**: `cargo test --ignored e2e_lnurl_pay` passes

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| description_hash mismatch | [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md) | Use `PayResponse::metadata_hash()` from same object — byte-identity guaranteed |
| Domain/TLS downtime stalls payouts | [ehash-lnurl-payment-receiving](wiki/topics/ehash-lnurl-payment-receiving.md) | BOLT12 continues working (onion-based, no HTTPS dep); LNURL is additive |
| lnurl-rs / ldk-node API breakage | [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md) | Pin versions explicitly; both pre-1.0 |
| Braiins threshold sizing unclear | [mint-liquidity-threshold-tuning](wiki/concepts/mint-liquidity-threshold-tuning.md) | Start with conservative threshold, tune empirically |

## Open Questions

- What domain to use for the Lightning Address? (e.g., `mint@ehash.example`)
- What `min_sendable` / `max_sendable` values? (Braiins minimum payout is ~100 sats)
- Should we support multiple names (e.g., per-miner addresses) or just one global `mint@domain`?

## Sources Consulted

- [ehash-lnurl-payment-receiving](wiki/topics/ehash-lnurl-payment-receiving.md) — Master playbook with full architecture
- [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md) — Concrete Rust recipe
- [lnurl-pay-spec](wiki/concepts/lnurl-pay-spec.md) — LUD-06 wire format
- [lightning-address](wiki/concepts/lightning-address.md) — LUD-16 well-known URL
- [lnurl-extensions-and-pitfalls](wiki/concepts/lnurl-extensions-and-pitfalls.md) — LUD-09/12/18 details
- [lud-21-payment-verification](wiki/concepts/lud-21-payment-verification.md) — Verify endpoint spec
- [ldk-node-payment-event-glue](wiki/concepts/ldk-node-payment-event-glue.md) — Event unification
- [lightning-address-domain-and-https](wiki/concepts/lightning-address-domain-and-https.md) — NixOS/Caddy/ACME
- [reverse-proxy-and-network-exposure](wiki/concepts/reverse-proxy-and-network-exposure.md) — TLS termination
- [mint-liquidity-threshold-tuning](wiki/concepts/mint-liquidity-threshold-tuning.md) — Braiins threshold sizing
