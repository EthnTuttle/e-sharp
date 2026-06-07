---
title: "Nutshell Mint Rate Limiting Implementation"
source: https://github.com/cashubtc/nutshell/blob/main/cashu/mint/limit.py
type: article
tags: [cashu, nutshell, rate-limiting, DoS-protection, python, reference-implementation, proxy-aware]
created: 2026-06-05
summary: "Canonical Cashu reference implementation (Python) rate limiting: two-tier IP-based throttling (60/min global, 20/min transaction), proxy-aware IP extraction, request size bounds, auth-specific limits, and watchdog circuit breaker. Uses slowapi with fixed-window-elastic-expiry strategy."
confidence: high
---

# Nutshell Mint Rate Limiting Implementation

## Two-Tier Rate Limiting Strategy

**Global limit** (all endpoints): `mint_global_rate_limit_per_minute = 60`
- Protects against general request flooding
- Applied per client IP

**Transaction limit** (mutation endpoints): `mint_transaction_rate_limit_per_minute = 20`
- Applied to: swap, mint, melt, restore, quote operations
- Protects expensive operations (blind signing, DB writes)
- Info/keys/keysets endpoints only get the global limit

**Auth limit**: `mint_auth_rate_limit_per_minute = 5`
- Separate rate for authentication endpoints
- Max 100 blind tokens per auth request

## IP Detection (Proxy-Aware)

Priority order for client IP extraction:
1. `CF-Connecting-IP` (Cloudflare deployments)
2. `X-Forwarded-For` (reverse proxy deployments)
3. Peer IP (direct connections)

Configuration:
- `mint_rate_limit_proxy_trust = True` — enables header-based IP extraction
- `mint_forwarded_allow_ips` — restricts which proxy IPs are trusted
- Localhost (`127.0.0.1`) is **exempt** from all rate limits (co-located services)

## Request Size Bounds

- `mint_max_request_length = 1000` — caps array sizes in REST API request bodies
- `mint_max_secret_length = 1024` — prevents oversized secret payloads
- `mint_max_witness_length = 1024` — prevents oversized witness data
- Max mint/melt amounts in sats — configurable economic limits
- Max balance cap — prevents unbounded token accumulation

## Watchdog Circuit Breaker

`mint_watchdog_enabled` — shuts down the mint entirely on balance mismatch detection. A financial integrity backstop that prevents continued operation when the accounting invariant (issued == backed) is violated.

## WebSocket Rate Limiting

- Separate `limit_websocket()` function for WS connections
- Read timeout: 600s
- Auth required on WebSocket connections

## Strategy Details

Uses Python `slowapi` library with **fixed-window-elastic-expiry** strategy:
- Fixed time window (1 minute)
- Window expiry resets on each new request within the window
- Simple, predictable, low memory overhead

## Key Deployment Finding

PR #910 (merged March 2026) made rate limiting the default — **before this, Nutshell mints ran WITHOUT rate limiting unless manually configured**. The PR was motivated by the realization that behind reverse proxies, all requests appeared to come from the proxy IP, making per-client limiting ineffective without proxy-trust configuration.

## Mapping to ehash-mint (axum/Rust)

| Nutshell Pattern | ehash-mint Equivalent |
|---|---|
| slowapi per-IP | tower-governor with SmartIpKeyExtractor |
| 60/min global | GovernorConfigBuilder::default().per_second(1).burst_size(60) |
| 20/min transaction | Separate GovernorLayer on mutation routes |
| localhost exempt | Custom key extractor returning None for 127.0.0.1 |
| mint_max_request_length | axum RequestBodyLimitLayer + custom array-size validation |
| watchdog | Balance assertion in keyset rotation / melt flow |
