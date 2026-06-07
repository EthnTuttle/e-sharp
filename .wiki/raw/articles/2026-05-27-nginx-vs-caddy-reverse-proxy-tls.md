---
title: "nginx vs Caddy in 2026 — reverse proxy & TLS termination"
source: "https://privatedevops.com/articles/nginx-vs-caddy-2026-reverse-proxy-comparison"
type: articles
ingested: 2026-05-27
tags: [reverse-proxy, tls, caddy, nginx, lets-encrypt, rate-limiting, http-api]
summary: "Comparison of nginx vs Caddy for fronting an HTTP API with automatic TLS and rate limiting. Flags that the Noise Sv2 port can't be fronted by an HTTP proxy."
credibility: medium
---

# nginx vs Caddy in 2026 — reverse proxy & TLS

Current comparison settling the proxy/TLS decision for a small single-API deployment.

## Key findings

- **Automatic TLS:** Caddy auto-provisions and renews Let's Encrypt/ZeroSSL certs with a ~3-line config and zero extra tooling; nginx needs separate Certbot + a renewal timer. For a single API on a custom domain, Caddy is the pragmatic pick.
- **Rate limiting:** both support it; Caddy's `rate_limit` block (key/events/window) is more readable, nginx finer-grained. Put rate limiting at the proxy so the `:8092` Cashu API isn't directly exposed.
- **Expose only what's needed:** terminate TLS at the proxy and reverse-proxy only the HTTP Cashu port; keep the **Noise Sv2 listener (:34266)** and bitcoind/LN RPC off the public surface — the Sv2 listener is raw TCP/Noise, **not HTTP**, so it bypasses the HTTP proxy and needs its own firewall/network scoping.
- **Performance:** nginx slightly ahead (~48k vs ~42k req/s; ~32MB vs ~58MB RAM at 10k conns) but both far exceed a mint's load. Caddy ships HTTP/3 by default since v2.6.
- **Recommendation:** Caddy for greenfield/minimal-config single-app; nginx if the team already has battle-tested configs.

## Relevance to e#

Front the Cashu HTTP API (:8092) with Caddy for automatic TLS + rate limiting. Critically, the Sv2 Noise port (:34266) is **not** HTTP — it cannot be TLS-terminated by Caddy/nginx and must be protected by firewall rules / a private network / VPN, with its own Noise authority key as the auth boundary.
