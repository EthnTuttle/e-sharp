---
title: "tower-governor: Rate Limiting Middleware for Axum/Tower"
source: https://docs.rs/tower-governor/latest/tower_governor/
type: article
tags: [rust, axum, tower, rate-limiting, middleware, tower-governor, token-bucket, implementation]
created: 2026-06-05
summary: "Direct axum integration for rate limiting via GovernorLayer. Token bucket semantics with burst allowance. Three key extraction strategies: PeerIp, SmartIp (reads proxy headers), Global. Per-route layering enables tiered rate limiting matching Nutshell's two-tier pattern."
confidence: medium
---

# tower-governor: Rate Limiting Middleware for Axum/Tower

## Overview

`tower-governor` wraps axum Router with configurable rate limits using token bucket semantics. The most direct path to adding application-level rate limiting to an axum-based Cashu mint.

## Configuration

```rust
use tower_governor::{GovernorConfigBuilder, GovernorLayer};

// Global: 60 requests per minute (1/sec with burst of 60)
let global_config = GovernorConfigBuilder::default()
    .per_second(1)
    .burst_size(60)
    .finish()
    .unwrap();

// Transaction endpoints: 20 requests per minute
let tx_config = GovernorConfigBuilder::default()
    .per_second(1)
    .burst_size(20)
    .finish()
    .unwrap();
```

## Key Extraction Strategies

- **PeerIpKeyExtractor** (default): Uses socket peer address. Fails behind proxies (sees proxy IP).
- **SmartIpKeyExtractor**: Reads `X-Forwarded-For`, `X-Real-IP`, `Forwarded` headers. Must trust proxy.
- **GlobalKeyExtractor**: Single shared bucket for all clients (DDoS protection only).

## Critical Implementation Notes

1. **Must use** `.into_make_service_with_connect_info::<SocketAddr>()` for IP extraction to work
2. **Must NOT** recreate config per-request — share via `Arc`
3. Per-route layering: apply different `GovernorLayer` configs to different route groups
4. Response headers (optional): `x-ratelimit-limit`, `x-ratelimit-remaining`, `x-ratelimit-after`

## Presets

- Default: 8 burst / 500ms replenish
- Secure: 2 burst / 4s replenish

## Per-Route Layering Pattern

```rust
let info_routes = Router::new()
    .route("/v1/info", get(info_handler))
    .route("/v1/keys", get(keys_handler))
    .layer(GovernorLayer { config: global_config });

let tx_routes = Router::new()
    .route("/v1/swap", post(swap_handler))
    .route("/v1/mint/quote/*", post(quote_handler))
    .route("/v1/melt/quote/*", post(melt_handler))
    .layer(GovernorLayer { config: tx_config });

let app = info_routes.merge(tx_routes);
```

## Mapping Nutshell Defaults to tower-governor

| Nutshell | tower-governor |
|---|---|
| 60/min global | per_second(1).burst_size(60) |
| 20/min transaction | per_second(1).burst_size(20) — separate layer on mutation routes |
| Localhost exempt | Custom KeyExtractor returning None for 127.0.0.1 |
| Proxy-aware IP | SmartIpKeyExtractor (or custom reading CF-Connecting-IP) |
| Auth 5/min | per_second(1).burst_size(5) — separate layer on auth routes |

## Limitations

- IP-based only — does not solve the fundamental privacy-rate-limiting tradeoff
- Behind Tor/VPN, all traffic appears as one client (or many single-request clients)
- Does not provide protocol-level rate limiting (use NUT-22 for that)
- No built-in support for per-user limits without custom KeyExtractor
