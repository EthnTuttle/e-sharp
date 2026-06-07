---
title: "NixOS Caddy module + Caddy automatic HTTPS"
source: "https://wiki.nixos.org/wiki/Caddy"
type: articles
ingested: 2026-05-28
tags: [nixos, caddy, acme, automatic-https, http-01, tls-alpn-01]
summary: "Stock NixOS Caddy auto-issues Let's Encrypt certs via HTTP-01/TLS-ALPN-01 with a one-line virtualHost config; DNS-01 is only needed for wildcards. The stock NixOS Caddy package does NOT include DNS provider plugins."
credibility: high
secondary_source: "https://caddyserver.com/docs/automatic-https"
---

# NixOS Caddy module + automatic HTTPS

Path: **domain**. NixOS wiki + official Caddy docs combined — the basic auto-TLS setup.

## Key findings

- **Minimum NixOS config**: `services.caddy.enable = true;` + `services.caddy.virtualHosts."mint.example.com".extraConfig = '' reverse_proxy http://localhost:8092 ''`. Caddy auto-issues a Let's Encrypt cert for any public hostname.
- `tls internal` produces a Caddy-signed cert — useful for local dev/CI without touching ACME quotas.
- For external ACME (e.g. via `security.acme`), point `tls` directive at `/var/lib/acme/<domain>/cert.pem` and `/key.pem`, and set the cert's `group = config.services.caddy.group` so Caddy can read the key.
- `reverse_proxy` supports unix sockets (`unix//run/foo.sock`) — useful if the mint listens on a socket rather than a TCP port.
- **Firewall**: `networking.firewall.allowedTCPPorts = [ 80 443 ];` is mandatory for Caddy's built-in ACME.
- **Caddy automatic HTTPS**: enables **HTTP-01 and TLS-ALPN-01 by default** and randomly picks per issuance — no config required. Either port 80 OR port 443 reachable is sufficient.
- **DNS-01 is only needed for wildcard certs** (`*.example.com`) or when both 80 and 443 are blocked externally. For a single-host mint with one hostname, HTTP-01/TLS-ALPN-01 is correct — no DNS provider plugin needed.
- Renewal is fully automatic, well before expiry.
- NixOS handles `cap_net_bind` for Caddy by default so it can bind 80/443 unprivileged.

## Relevance to e#

The default deployment path is one-line: `services.caddy.virtualHosts."mint.<domain>".extraConfig` with `reverse_proxy` to the mint's `:8092`. No DNS plugin, no `security.acme`. Open 80+443 on the firewall.
