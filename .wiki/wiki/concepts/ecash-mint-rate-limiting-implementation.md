---
title: "Ecash Mint Rate Limiting Implementation"
category: concept
sources:
  - raw/articles/2026-06-05-nutshell-rate-limiting-implementation.md
  - raw/articles/2026-06-05-tower-governor-axum-rate-limiting.md
  - raw/articles/2026-06-05-cdk-dos-protection-changelog.md
  - raw/articles/2026-06-05-nut24-http-402-payment-gating.md
created: 2026-06-05
updated: 2026-06-05
tags: [security, rate-limiting, axum, tower-governor, implementation, DoS-protection, ehash-mint]
aliases: [rate limiting implementation, tower-governor setup, mint rate limiting]
confidence: high
volatility: warm
verified: 2026-06-05
summary: "Concrete implementation guide for adding tiered rate limiting to ehash-mint's axum HTTP server. Maps Nutshell's production defaults to tower-governor configuration. Covers proxy-aware IP extraction, per-endpoint tiers, request size bounds, and CDK-inherited protections."
---

# Ecash Mint Rate Limiting Implementation

> ehash-mint currently has NO application-level rate limiting — only TraceLayer (tracing) and CompressionLayer (compression). This article maps the concrete implementation path using tower-governor, informed by Nutshell's production defaults and CDK's built-in protections.

## Current State (ehash-mint)

```rust
// crates/ehash-mint/src/http/mod.rs — current middleware stack
let app = app
    .layer(TraceLayer::new_for_http())
    .layer(CompressionLayer::new());
```

Missing:
- IP-based rate limiting
- Request body size limits
- Per-endpoint tiering
- Proxy-aware IP extraction

## Target Architecture: Three-Tier Rate Limiting

### Tier 1: Reverse Proxy (Caddy) — already documented

Network-level connection limits and basic flooding protection. Caddy's `rate_limit` directive handles the first line of defense. See [[reverse-proxy-and-network-exposure]].

### Tier 2: Application Rate Limiting (tower-governor)

**Dependency:** `tower-governor = "0.6"`

**Configuration matching Nutshell defaults:**

```rust
use tower_governor::{GovernorConfigBuilder, GovernorLayer, key_extractor::SmartIpKeyExtractor};

// Global: 60 requests per minute (all endpoints)
let global_governor = GovernorConfigBuilder::default()
    .per_second(1)
    .burst_size(60)
    .key_extractor(SmartIpKeyExtractor)
    .finish()
    .unwrap();

// Transaction: 20 requests per minute (mutation endpoints)
let tx_governor = GovernorConfigBuilder::default()
    .per_second(1)
    .burst_size(20)
    .key_extractor(SmartIpKeyExtractor)
    .finish()
    .unwrap();

// Auth: 5 requests per minute (auth endpoints)
let auth_governor = GovernorConfigBuilder::default()
    .per_second(1)
    .burst_size(5)
    .key_extractor(SmartIpKeyExtractor)
    .finish()
    .unwrap();
```

**Per-route application:**

```rust
// Read-only endpoints (generous limits)
let info_routes = Router::new()
    .route("/v1/info", get(...))
    .route("/v1/keys", get(...))
    .route("/v1/keysets", get(...))
    .route("/v1/keysets/lifecycle", get(...))
    .route("/v1/info/bolt12-offer", get(...))
    .layer(GovernorLayer { config: Arc::clone(&global_governor) });

// Mutation endpoints (strict limits)
let tx_routes = Router::new()
    .route("/v1/swap", post(...))
    .route("/v1/mint/quote/*", post(...))
    .route("/v1/melt/quote/*", post(...))
    .route("/v1/restore", post(...))
    .route("/v1/checkstate", post(...))
    .layer(GovernorLayer { config: Arc::clone(&tx_governor) });
```

**Critical setup requirement:**
```rust
// MUST use this for IP extraction to work
axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
```

### Tier 3: CDK Built-in Protections (inherited)

CDK ≥ v0.15.0 provides (no additional code needed):
- `max_inputs = 1000` per transaction
- `max_outputs = 1000` per transaction
- Secret length limit: 1024 bytes
- Witness length limit: 1024 bytes
- Quote state transition validation (prevents replay)
- Batched proof queries (prevents pool exhaustion)

## Proxy-Aware IP Extraction

`SmartIpKeyExtractor` reads headers in priority order:
1. `X-Forwarded-For`
2. `X-Real-IP`
3. `Forwarded`
4. Peer socket address

For Caddy specifically, add `CF-Connecting-IP` support if behind Cloudflare. Consider a custom extractor:

```rust
// Custom extractor that also handles CF-Connecting-IP
// and exempts localhost (co-located services like the Sv2 listener)
```

**Localhost exemption:** Internal services (Sv2 listener calling back to the mint) should bypass rate limiting. Nutshell exempts `127.0.0.1` — ehash-mint should do the same.

## Request Body Size Limits

Add `tower_http::limit::RequestBodyLimitLayer`:

```rust
use tower_http::limit::RequestBodyLimitLayer;

let app = app
    .layer(RequestBodyLimitLayer::new(1024 * 1024))  // 1MB max body
    .layer(GovernorLayer { config: global_governor })
    .layer(TraceLayer::new_for_http())
    .layer(CompressionLayer::new());
```

CDK's `MAX_PAYLOAD_SIZE = 10MB` is the upstream default — ehash-mint should tighten this for the pool context where legitimate requests are small.

## Monitoring & Alerting

Rate limiting is only useful if you know when it fires:

```rust
// tower-governor emits tracing events on limit hits
// TraceLayer already captures these — add alerting on:
// - Sustained 429 responses (potential attack)
// - Sudden burst from single IP (scanning/probing)
// - Rate limit hits on /v1/restore specifically (potential collision attack)
```

## Future: NUT-22 Blind Auth (Protocol-Level)

The long-term answer is NUT-22 blind authentication tokens:
- Each protected request costs one BAT (single-use)
- `bat_max_mint` caps issuance rate
- CDK already has auth header extraction in `cdk-axum/src/auth.rs`
- Requires: OAuth/OIDC provider integration (NUT-21 layer)

For ehash-mint specifically: the Sv2 Noise authentication could serve as the NUT-21 identity source, issuing BATs to authenticated miners for HTTP API access.

## Implementation Priority

1. **Immediate** (low effort, high impact): Add `tower-governor` with Nutshell defaults
2. **Soon** (medium effort): Request body size limits, localhost exemption, proxy-trust config
3. **Medium-term**: NUT-22 blind auth gating expensive endpoints
4. **Monitoring**: Alert on sustained rate-limit hits, anomalous patterns

## See Also

- [[ecash-mint-dos-threat-model|Ecash Mint DoS Threat Model]] ([Ecash Mint DoS Threat Model](../concepts/ecash-mint-dos-threat-model.md)) — what this protects against
- [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md)) — Tier 1 boundary
- [[cashu-blind-authentication|Cashu Blind Authentication (NUT-21/22)]] ([Cashu Blind Authentication](../concepts/cashu-blind-authentication.md)) — protocol-level auth
- [[observability-and-logging|Observability & Logging]] ([Observability & Logging](../concepts/observability-and-logging.md)) — monitoring integration

## Sources

- [Nutshell Rate Limiting](../../raw/articles/2026-06-05-nutshell-rate-limiting-implementation.md) — reference defaults
- [tower-governor](../../raw/articles/2026-06-05-tower-governor-axum-rate-limiting.md) — Rust/axum middleware
- [CDK DoS Protection](../../raw/articles/2026-06-05-cdk-dos-protection-changelog.md) — inherited protections
- [NUT-24 HTTP 402](../../raw/articles/2026-06-05-nut24-http-402-payment-gating.md) — economic rate limiting alternative
