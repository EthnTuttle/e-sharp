---
title: "Lightning over Tor — Modes, Reliability & Privacy Limits"
category: concept
sources:
  - raw/articles/2026-07-29-lightning-over-tor-reliability-critique.md
  - raw/articles/2026-07-29-ldk-server-tor-config.md
  - raw/articles/2026-07-29-bolt7-onion-addr-socks5-rfc1928.md
created: 2026-07-29
updated: 2026-07-29
tags: [tor, lightning, socks5, hybrid-mode, onion-v3, reliability, force-close, privacy]
aliases: [tor lightning, hybrid mode, lightning onion, tor node]
confidence: high
volatility: warm
verified: 2026-07-29
summary: "Lightning-over-Tor has three modes: outbound-only (dial onion peers, no inbound), full (external hidden service for inbound), and hybrid (clearnet + Tor, the community-recommended default for routing nodes). SOCKS5 port 9050 is the Tor daemon; only Tor v3 is supported. Pure-Tor is less reliable — 3-5s latency causes pong-timeout drops and reconnect deadlocks (LND #6128: 40h stuck), and erodes the CLTV force-close window. Tor hides only the node IP; short_channel_id→UTXO linkage, gossip, and balance probing remain exposed."
---

# Lightning over Tor — Modes, Reliability & Privacy Limits

Operational reality of running (or reaching) Lightning nodes over Tor.

## Three modes

- **Outbound-only:** dial `.onion` peers via a SOCKS5 proxy; node stays unreachable inbound but its real IP is hidden for outbound. The minimal tool when you just need to reach a specific Tor-only peer. (This is what the [[ldk-node-socks5-onion-dialing|ldk-node SOCKS5 patch]] provides.)
- **Full Tor:** add an external Tor **hidden service** (`torrc` `HiddenServiceDir`/`Port`), advertised via announcement addresses, for inbound. LDK/ldk-server do not create hidden services themselves.
- **Hybrid (clearnet + Tor):** dial onion peers over Tor, reach clearnet peers directly, advertise both. Community consensus (Lightning Labs docs, RaspiBlitz, blckbx) for routing nodes — maximizes availability while limiting latency. `tor.skip-proxy-for-clearnet-targets=true` (LND) / `always-use-proxy=false` (CLN). Stream isolation is incompatible with skip-proxy.

## Ports & versions

- SOCKS5 **9050** = Tor daemon (LND/CLN default); **9150** = Tor Browser/Orbot. Control 9051/9151.
- **Only Tor v3** onion addresses are supported; v2 (BOLT #7 descriptor type 3) was removed by Tor in 2021. See [[ldk-node-socks5-onion-dialing]] for the v3 encoding.

## Why pure-Tor is discouraged

- **Latency → disconnects:** 3–5s peer round-trips miss ping/pong deadlines, causing spurious drops. Mitigate with `no-disconnect-on-pong-failure`.
- **Reconnect deadlocks:** stale onion address after restart → peers dial the old `.onion` forever (LND #6128: ~25 peers stuck 40h). Persist the onion key.
- **Force-close risk:** Tor latency consumes blocks from the CLTV safety window before problems are detected (LND `OutgoingBroadcastDelta` default only 10 blocks). Use ≥40-block `cltv_expiry_delta`.
- **Timeouts:** LND `connectiontimeout` default is **2m** — right for Tor circuit builds; don't shrink below ~60s.

## Privacy is narrower than assumed

Tor masks **only the node's IP** in `node_announcement`. It does NOT hide:
- `short_channel_id` → the exact funding block/tx/output → on-chain UTXO linkage.
- Public gossip: channels, capacity, fee policy, graph position.
- Balance probing (10–20 HTLC probes per channel) and HTLC timing correlation — application-layer, Tor is no defense.

## See Also

- [[ldk-node-socks5-onion-dialing]] — the concrete SOCKS5 outbound-dial implementation for ldk-node
- [[lsp-trust-privacy-tradeoffs]] — related privacy-vs-connectivity tradeoffs
- [[ldk-channel-state-persistence]] — force-close/channel-state context
