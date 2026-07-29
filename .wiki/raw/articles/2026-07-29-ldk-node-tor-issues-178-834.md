---
title: "ldk-node issues #178 & #834 — no native Tor; SOCKS5 fork pattern"
source: "https://github.com/lightningdevkit/ldk-node/issues/178"
type: articles
ingested: 2026-07-29
tags: [ldk-node, tor, socks5, onion, feature-request, fork, clearnet-leak]
summary: "Upstream ldk-node has NO native Tor/SOCKS5 support (issue #178, open since Oct 2023). Issue #834 documents a working fork adding a TorConfig that routes .onion peers through a SOCKS proxy — its lesson is that HTTP calls (RGS gossip, scoring, LNURL-auth) bypass the proxy and leak over clearnet."
credibility: high
---

# ldk-node #178 & #834 — Tor support status

Primary-source proof that native Tor support is absent upstream and tracked, plus a fork blueprint.

## Key findings

- **#178 "Allow connecting to Tor nodes"** — opened Oct 30 2023, still OPEN, no linked PRs. There is no built-in mechanism to dial `.onion` peers or configure a SOCKS proxy in upstream ldk-node.
- **#834 "TorConfig: HTTP calls bypass SOCKS proxy"** — reporter runs an Android node with embedded Tor (Arti) and has a **working fork** adding a `TorConfig` that routes `.onion` peer connections through a SOCKS proxy.
  - Their fork only proxies peer connections; **HTTP calls bypass the proxy** — RGS gossip sync, pathfinding scoring, LNURL-auth all go over clearnet.
  - Root cause: the HTTP client (`bitreq`) supports HTTP CONNECT but not SOCKS5.
- **Naming caveat:** #834's "TorConfig" is the *reporter's fork*, not upstream. Upstream ldk-node still has no Tor config type.
- The pattern is SOCKS5-client dialing to an external/embedded Tor SOCKS port — not a built-in hidden service.

## Relevance to e#

Confirms the patch is real and upstreamable. The clearnet-leak footgun is sidestepped in the e# design by onion-peer-only scope (chain source is a local bitcoind, not a remote Tor-only endpoint).
