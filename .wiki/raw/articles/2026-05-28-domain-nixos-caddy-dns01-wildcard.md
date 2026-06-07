---
title: "NixOS Caddy DNS-01 / wildcard certs via security.acme (aottr)"
source: "https://aottr.dev/posts/2024/08/homelab-setting-up-caddy-reverse-proxy-with-ssl-on-nixos/"
type: articles
ingested: 2026-05-28
tags: [nixos, caddy, acme, dns-01, wildcard, sops-nix, agenix]
summary: "Stock NixOS Caddy lacks DNS provider plugins. Escape hatch: use NixOS security.acme with dnsProvider, then point Caddy's tls directive at the issued PEM files. Only needed for wildcards or when 80/443 are blocked."
credibility: medium
---

# NixOS Caddy + DNS-01 (wildcard escape hatch)

Path: **domain**. The NixOS-specific gotcha for when basic HTTP-01 won't do.

## Key findings

- **Important NixOS gotcha**: the stock `services.caddy` package does NOT include DNS provider plugins. If you need DNS-01 (wildcards `*.example.com`, or no public 80/443), you must either:
  - Override the Caddy build with `withPlugins`, or
  - Sidestep Caddy's built-in ACME entirely by using NixOS's `security.acme` module with `dnsProvider = "cloudflare"` (or similar), then point Caddy's `tls` directive at the issued PEM files in `/var/lib/acme/<domain>/`.
- Required `security.acme` config: `defaults.email`, `acceptTerms = true`, per-cert `group = config.services.caddy.group` so Caddy can read the private key.
- `environmentFile` carries the DNS API token; **prefer sops-nix or agenix** rather than plain Nix-store text (which is world-readable — see the existing [[secrets-management]] concept).
- `dnsResolver = "1.1.1.1:53"` + `dnsPropagationCheck = true` make ACME stable.
- **For a single hostname with public 80/443, none of this is needed** — Caddy's built-in HTTP-01 path is simpler.

## Relevance to e#

Default e# deployment is one hostname, 80+443 open → ignore this article. Adopt only when you need wildcards (multi-tenant mint, `*.mint.<domain>`) or run behind CG-NAT. When you do adopt it, the DNS API token must come through sops-nix/agenix, not plain config.
