---
title: "CDK DoS Protection Features (v0.13-v0.16 Changelog)"
source: https://github.com/cashubtc/cdk/blob/main/CHANGELOG.md
type: article
tags: [cdk, DoS-protection, rate-limiting, security, changelog, rust, max-inputs, max-outputs]
created: 2026-06-05
summary: "Timeline of security features in CDK (Cashu Development Kit for Rust). v0.15.0 added input/output limits for DoS prevention, NUT-21/22 became always-compiled in v0.13.0, batched queries for pool exhaustion prevention in v0.14.3, and secret zeroization in v0.12.0."
confidence: high
---

# CDK DoS Protection Features

## Timeline

### v0.12.0
- Cryptographic secrets zeroized on drop (prevents memory exposure via process inspection/swap)

### v0.13.0
- NUT-21/NUT-22 authentication **always compiled** (no longer optional feature flag)
- Signals: auth is considered essential infrastructure, not optional

### v0.14.0
- `keyset_amounts` tracking table for audit trail and fraud detection
- State: tracks per-keyset issuance amounts for accounting invariant checks

### v0.14.3
- Batched proof witness queries "to prevent pool exhaustion"
- Evidence of real resource exhaustion issues in production CDK deployments
- Database connection pool: default 20 connections, 10s timeout
- Separate auth database connection pool

### v0.15.0
- **`max_inputs` (default 1000) and `max_outputs` (default 1000)** per transaction
- Explicitly documented as preventing DoS attacks on swap/melt operations
- Rejects oversized requests before processing (fail-fast)
- Secret and witness length limits added (1024 bytes each)
- Input and output limits for swap, melt, and other transactions
- Glob pattern support for NUT-21/22 route validation

### v0.15.1
- Additional secret/witness length limit enforcement at parsing layer

### v0.16.0
- NUT-22 auth token padding fix for compatibility
- Check-state endpoint validates input count before DB query (prevents amplification)

## Key Security Patterns in CDK

**Fail-fast input validation:**
- Count limits checked before any crypto operations
- Size limits checked at deserialization
- Quote state transition validation prevents replay of already-paid quotes

**Resource management:**
- Connection pool limits (20 default, 10s timeout)
- Separate auth database (isolates auth load from transaction load)
- Batched queries to avoid N+1 patterns under load

**Cryptographic hygiene:**
- ZeroizeOnDrop on secret types (though Issue #979 notes `Clone` still allows copies)
- DLEQ proof validation on blind auth tokens

## CDK Wallet Rate Limiting Gap

CDK wallets have NO client-side rate limiting (as of June 2026):
- Issue #1642: open proposal for token-bucket wrapper on Transport trait
- Issue #1914: `restore()` fires ~36 requests in tight loop, trips nutshell's 60/min limit
- HTTP 429 responses are mishandled: status code dropped before body parsing (reqwest transport)
- Coco (cashu-ts) uses 25-token bucket with 25/min refill as reference

**Implication for mints:** Cannot rely on well-behaved clients. Server-side protection is mandatory.

## Applicability to ehash-mint

ehash-mint uses CDK as its underlying library. Current CDK version determines which protections are inherited:
- If on CDK ≥ v0.15.0: max_inputs/max_outputs are enforced by CDK itself
- NUT-21/22 auth headers are parsed by `cdk-axum/src/auth.rs` but enforcement must be configured
- Connection pool settings should be tuned for expected hashrate submission volume
- The wallet rate-limiting gap means ehash-mint's Sv2 share submission path (non-HTTP) is the natural throttle — but the HTTP Cashu API remains exposed
