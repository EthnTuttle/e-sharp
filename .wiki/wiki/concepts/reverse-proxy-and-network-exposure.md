---
title: "Reverse Proxy & Network Exposure"
category: concept
sources:
  - raw/articles/2026-05-27-nginx-vs-caddy-reverse-proxy-tls.md
created: 2026-05-27
updated: 2026-05-27
tags: [reverse-proxy, tls, caddy, nginx, network-security, firewall, sv2-noise, http-api]
aliases: [tls termination ehash, caddy ehash, exposing the mint]
confidence: medium
volatility: warm
verified: 2026-05-27
summary: "The mint exposes a heterogeneous set of ports: an HTTP Cashu API (:8092) that should sit behind a TLS-terminating reverse proxy, and a raw Noise Sv2 listener (:34266) plus RPC ports that cannot be HTTP-proxied and must be firewalled or kept on a private network."
---

# Reverse Proxy & Network Exposure

> e#'s listeners are not uniform, and that drives the exposure model. The Cashu HTTP API is a normal web endpoint; the Sv2 Noise listener is a raw encrypted TCP protocol; the RPC ports are internal. Each needs a different boundary.

## The HTTP Cashu API (:8092) — proxy + TLS

Front the Cashu HTTP API with a reverse proxy that terminates TLS and rate-limits:

- **Caddy** auto-provisions and renews Let's Encrypt/ZeroSSL certs in a ~3-line config and ships HTTP/3 by default — the pragmatic pick for a single API on a custom domain.
- **nginx** is slightly faster and finer-grained but needs separate Certbot + a renewal timer; choose it if the team already has battle-tested configs.

Either way, put **rate limiting at the proxy** so `:8092` isn't directly exposed, and reverse-proxy *only* that port. Performance is a non-issue (both far exceed a mint's load).

## The Sv2 Noise listener (:34266) — not HTTP

The critical nuance: the Sv2 listener speaks **raw Noise-encrypted TCP, not HTTP**, so it **cannot be TLS-terminated by Caddy/nginx** and bypasses the HTTP proxy entirely. Its security boundary is:

- The **Noise authority key** itself (the cryptographic auth between JDC and mint — see [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md))).
- **Firewall rules / private network / VPN** restricting who can reach :34266. In pool mode the JDC connects to the mint; scope that to known peers rather than `0.0.0.0` on the public internet where possible.

## RPC and internal ports

bitcoind RPC, the LDK ports, and any mint admin/web port should stay on localhost or a private network, never publicly exposed. The default mint config already binds the Cashu API to `127.0.0.1` (proxy in front) while the Sv2 listener binds `0.0.0.0` — review that against the actual network topology.

## See Also

- [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md)) — the Noise authority key is the Sv2 port's auth boundary
- [[bitcoin-lightning-mint-operations|Bitcoin/Lightning/Mint Operations]] ([Bitcoin/Lightning/Mint Operations](../concepts/bitcoin-lightning-mint-operations.md)) — which services own which ports
- [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md)) — RestrictAddressFamilies on the unit
- [[lightning-address|Lightning Address (LUD-16)]] ([Lightning Address (LUD-16)](../concepts/lightning-address.md)) — adds `.well-known/lnurlp/*` + callback URL behind this same proxy (TLS + CORS)
- [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md)) — the routes the proxy fronts
- [[lightning-address-domain-and-https|Lightning Address Domain & HTTPS]] ([Lightning Address Domain & HTTPS](../concepts/lightning-address-domain-and-https.md)) — concrete NixOS-Caddy-ACME wiring of this decision
- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md))
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [nginx vs Caddy in 2026](../../raw/articles/2026-05-27-nginx-vs-caddy-reverse-proxy-tls.md) — TLS automation, rate limiting, and the Sv2-port-isn't-HTTP nuance
