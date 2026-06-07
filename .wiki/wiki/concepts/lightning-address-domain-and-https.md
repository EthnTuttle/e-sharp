---
title: "Lightning Address Domain & HTTPS Strategy (NixOS + Caddy)"
category: concept
sources:
  - raw/articles/2026-05-28-domain-nixos-caddy-acme.md
  - raw/articles/2026-05-28-domain-letsencrypt-rate-limits.md
  - raw/articles/2026-05-28-domain-lightning-address-reverse-proxy.md
  - raw/articles/2026-05-28-domain-nixos-caddy-dns01-wildcard.md
created: 2026-05-28
updated: 2026-05-28
tags: [nixos, caddy, acme, letsencrypt, lightning-address, well-known, dns-01, reverse-proxy]
aliases: [caddy lightning address, ehash domain, acme rate limits]
confidence: high
volatility: warm
verified: 2026-05-28
summary: "Default plan for hosting the mint's Lightning Address on NixOS: subdomain (or apex via handle_path) + Caddy + HTTP-01 ACME. Use the staging environment during bring-up to avoid the 5-duplicate-certs/7-days lockout. Stock NixOS Caddy lacks DNS plugins — only adopt DNS-01 when you need wildcards."
---

# Lightning Address Domain & HTTPS Strategy (NixOS + Caddy)

> The [[lightning-address|Lightning Address (LUD-16)]] ([Lightning Address (LUD-16)](../concepts/lightning-address.md)) endpoints need HTTPS with a valid WebPKI cert, CORS, and public reachability. The deployment side already chose Caddy ([[reverse-proxy-and-network-exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md))); this concept covers the concrete NixOS/Caddy/ACME wiring for the mint's domain.

## Default plan: subdomain + HTTP-01

For one host with public 80+443:

```nix
networking.firewall.allowedTCPPorts = [ 80 443 ];
services.caddy = {
  enable = true;
  virtualHosts."mint.example.com".extraConfig = ''
    reverse_proxy http://localhost:8092
  '';
};
```

Caddy auto-issues a Let's Encrypt cert via **HTTP-01 or TLS-ALPN-01** (picks per issuance; either port 80 OR 443 reachable suffices). Renewal is fully automatic. **No DNS plugin or `security.acme` needed** for this case. NixOS gives Caddy `cap_net_bind` by default so it can bind 80/443 unprivileged.

For local dev/CI, `tls internal` produces a Caddy-signed cert and avoids ACME entirely.

## Apex-domain Lightning Address (more ergonomic)

A Lightning Address on the apex (`mint@example.com`) reads better than on a subdomain. The pattern is to reverse-proxy **only** `/.well-known/lnurlp/*` to the mint and leave the rest of the apex to a regular website:

```caddy
example.com {
    handle_path /.well-known/lnurlp/* {
        reverse_proxy https://mint-backend.internal:8092
    }
    # Other routes serve a static site / docs / 404
}
```

One domain can serve N Lightning Addresses naturally (each `<name>` is a different path component) — future-proofs the design.

## The rate-limit gotcha

Let's Encrypt has hard limits that bite during rapid redeploys:

- **5 duplicate certs per exact identifier set per 7 days** — the one you actually hit when iterating on a Caddy/firewall/DNS config.
- 50 certs per registered domain per 7 days (loose, but shared across subdomains).
- 5 failed validations per identifier per account per hour — easy to trip while debugging.

**During bring-up, point Caddy at staging:**

```caddy
{
    acme_ca https://acme-staging-v02.api.letsencrypt.org/directory
}
```

Staging has ~unlimited quotas. Switch to production only when the deploy is stable. Getting locked out of cert issuance during a money-handling-service launch is the exact failure mode this avoids.

## When you actually need DNS-01

DNS-01 is required for **wildcards** (`*.mint.example.com`) or when both 80 and 443 are blocked externally (CG-NAT, restrictive ISP). For a single hostname with public 80/443, ignore it.

When you do need it, there's a NixOS-specific gotcha: **the stock `services.caddy` package does not include DNS provider plugins.** Two options:

1. Override the Caddy build with `withPlugins`.
2. Sidestep Caddy's built-in ACME by using NixOS's `security.acme` module with `dnsProvider = "cloudflare"` (etc.), then point Caddy's `tls` directive at the issued PEM files in `/var/lib/acme/<domain>/`. Required config: `defaults.email`, `acceptTerms = true`, per-cert `group = config.services.caddy.group` so Caddy can read the key. Use `dnsResolver = "1.1.1.1:53"` + `dnsPropagationCheck = true` for stability.

In either case, the **DNS API token must come through sops-nix/agenix** ([[secrets-management]] ([Secrets Management](../concepts/secrets-management.md))) — not plain Nix-store text, which is world-readable.

## Service ordering

Caddy will start whether or not the mint is up — it just 502s. To avoid spurious startup failures, add `after = [ "ehash-mint.service" ]; wants = [ "ehash-mint.service" ];` to the Caddy unit. CORS headers on the well-known and callback paths are required for browser wallets ([[lightning-address|Lightning Address]] ([Lightning Address](../concepts/lightning-address.md))) — set them in Caddy.

## See Also

- [[lightning-address|Lightning Address (LUD-16)]] ([Lightning Address (LUD-16)](../concepts/lightning-address.md)) — what these endpoints serve
- [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md)) — the broader proxy/TLS decision; this concept is its concrete NixOS instantiation
- [[nixos-deployment|NixOS Deployment]] ([NixOS Deployment](../concepts/nixos-deployment.md)) — how the Caddy module ships
- [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md)) — DNS API token custody when DNS-01 is needed
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [NixOS Caddy + automatic HTTPS](../../raw/articles/2026-05-28-domain-nixos-caddy-acme.md) — basic auto-TLS setup
- [Let's Encrypt rate limits](../../raw/articles/2026-05-28-domain-letsencrypt-rate-limits.md) — the 5-duplicate-certs / 7-day ceiling
- [Lightning Address reverse-proxy pattern](../../raw/articles/2026-05-28-domain-lightning-address-reverse-proxy.md) — apex-domain `handle_path` pattern
- [NixOS Caddy DNS-01 escape hatch](../../raw/articles/2026-05-28-domain-nixos-caddy-dns01-wildcard.md) — when stock Caddy isn't enough
