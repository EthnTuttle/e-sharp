---
title: "Lightning over Tor — reliability, latency & privacy limits (contrarian)"
source: "https://blckbx.github.io/lnd-hybrid-mode/"
type: articles
ingested: 2026-07-29
tags: [tor, lightning, reliability, hybrid-mode, force-close, latency, privacy, reconnect-deadlock]
summary: "Pure-Tor Lightning nodes have measurably worse reliability: 3-5s peer round-trips cause pong-timeout disconnects, onion-address churn causes reconnect deadlocks (LND #6128: peers stuck 40h), and latency erodes the CLTV safety window (force-close risk). Community consensus favors hybrid (clearnet+Tor). Tor hides only the node IP — short_channel_id→UTXO linkage, gossip graph, and balance probing remain exposed."
credibility: high
---

# Lightning over Tor — the contrarian case

Why Tor is not a reliability win, and what it does not protect.

## Reliability & latency

- Tor's relay network has circuit/relay failures and capacity limits outside operator control — degrades node uptime and peering competitiveness.
- **Latency:** a healthy peer can take **3–5s** to respond over Tor — long enough to miss ping/pong deadlines and trigger spurious disconnects. Felt cost framed as "~8s for a transfer."
- **Reconnect deadlock:** when a hidden-service address rotates on restart, peers keep dialing the stale `.onion`. LND issue #6128 saw ~25 Tor peers stuck disconnected **40+ hours** with no auto-recovery. Mitigate with a persistent onion key + `no-disconnect-on-pong-failure` + widened flap timers.
- **Force-close risk:** Tor latency consumes blocks from the CLTV safety window before a problem is even detected; LND's default `OutgoingBroadcastDelta` is only 10 blocks. Recommend ≥40-block `cltv_expiry_delta`.

## Config knobs (LND/CLN)

- SOCKS5 port **9050** = Tor daemon (LND/CLN default); **9150** = Tor Browser/Orbot. Control port 9051/9151.
- LND `connectiontimeout` default **2m** — the right order of magnitude for Tor circuit builds; do not shrink below ~60s.
- Hybrid: `tor.skip-proxy-for-clearnet-targets=true` (LND) / `always-use-proxy=false` (CLN); stream isolation is incompatible with skip-proxy.

## Privacy limits

- Tor masks **only the node's IP** in `node_announcement`. It does NOT hide: `short_channel_id` → on-chain funding UTXO linkage, public gossip (channels/capacity/fees/graph), balance probing (10–20 HTLC probes/channel), or HTLC timing correlation.

## Relevance to e#

For a mint that needs to *reach* a specific Tor-only peer, outbound-onion-dial is the right minimal tool — but set expectations: Tor is not a reliability or full-anonymity win. Use a Tor-sized connect timeout (~60s) and a distinct reconnect WARN to mitigate the deadlock footgun.
