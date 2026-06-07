---
title: "Static Channel Backups (Bitcoin Optech topic)"
source: "https://bitcoinops.org/en/topics/static-channel-backups/"
type: articles
ingested: 2026-05-27
tags: [lightning, channel-backups, scb, fund-loss, ldk, disaster-recovery]
summary: "Bitcoin Optech reference on static channel backups: why SCBs only capture channel config (not live balance), and why losing channel state risks fund loss."
credibility: high
---

# Static Channel Backups (Bitcoin Optech)

Landmark reference establishing why losing Lightning channel state is so dangerous.

## Key findings

- SCBs store only peer + channel-config data; they change only when a channel opens/closes, **not** on every payment — so they **cannot capture live balance**.
- Losing channel state means you can't prove your current balance; a dishonest peer can broadcast an old state to steal funds.
- Recovery relies on peer honesty: a node with only SCBs signals data loss to prompt the peer to close at current balances — but this **signals weakness** and invites theft attempts.
- Safeguard: if you actually retained revocations, you can issue a justice/breach-remedy transaction seizing all of a lying peer's funds.
- **Hard limit:** if both peers lose state, or the remote peer is permanently offline, SCBs cannot recover funds at all.

## Relevance to e#

The e# melt path uses an LDK node. SCBs are a last resort, not a backup strategy — they don't protect live balances. This argues for **redundant, real-time channel-state persistence** (see the LDK ChannelManager persistence rules), not just static backups.
