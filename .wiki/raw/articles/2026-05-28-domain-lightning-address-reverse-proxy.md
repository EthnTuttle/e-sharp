---
title: "Lightning Address reverse-proxy pattern (apex + handle_path)"
source: "https://zechendorf.com/2023/08/07/how-to-configure-nginx-for-lightning-addresses.html"
type: articles
ingested: 2026-05-28
tags: [lightning-address, caddy, nginx, reverse-proxy, apex-domain, handle-path]
summary: "Apex-domain Lightning Address (name@example.com) by reverse-proxying ONLY /.well-known/lnurlp/* to the mint backend; the rest of the apex can serve a website. One domain serves N Lightning Addresses naturally."
credibility: medium
---

# Lightning Address reverse-proxy pattern

Path: **domain**. Practical pattern for serving an apex-domain Lightning Address without taking over the whole apex.

## Key findings

- **The whole contract**: HTTP GET on `https://<domain>/.well-known/lnurlp/<name>` returning LNURL-pay JSON. No special headers/CORS required at the protocol level (browser wallets do require CORS — set it).
- **Apex (`name@example.com`)** is the user-friendly target because it mirrors email; **subdomain (`name@mint.example.com`)** is less ideal aesthetically but operationally simpler.
- **Standard pattern — reverse-proxy ONLY `/.well-known/lnurlp/*`** to the mint, leaving the rest of the apex to a website. In Caddy terms:
  ```
  handle_path /.well-known/lnurlp/* {
      reverse_proxy https://mint-backend.internal:port
  }
  ```
- **One domain can serve N Lightning Addresses** — each maps to a different `<name>` path component. Natural fit for a multi-tenant mint or future expansion.

## Relevance to e#

If e# wants `mint@<domain>` on the apex (most ergonomic), use `handle_path /.well-known/lnurlp/*` in Caddy on the apex hostname. If sticking to a subdomain (`mint@mint.<domain>`), the whole subdomain can reverse-proxy to the mint — simpler, but uglier identifier.
