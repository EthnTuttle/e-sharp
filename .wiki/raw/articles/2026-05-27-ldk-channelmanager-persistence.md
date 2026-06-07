---
title: "LDK — setting up a ChannelManager & persistence rules (official)"
source: "https://lightningdevkit.org/building-a-node-with-ldk/setting-up-a-channel-manager/"
type: articles
ingested: 2026-05-27
tags: [lightning, ldk, channelmonitor, channelmanager, persistence, fund-loss, backups]
summary: "Official LDK docs on the Persist trait: ChannelMonitors must be durably written to disk before returning or funds may be lost; never restore a ChannelManager against stale monitors."
credibility: high
secondary_source: "https://docs.lightning.engineering/lightning-network-tools/lnd/disaster-recovery"
---

# LDK — ChannelManager & persistence rules

Official LDK docs. Governs how the e# LDK node must persist channel state — the single most important operational constraint for the melt path.

## Key findings

- The `Persist` trait (`persist_new_channel`, `update_persisted_channel`) requires durably writing the `ChannelMonitor`/`ChannelMonitorUpdate` to disk **before returning**: "you must ensure ChannelMonitors are durably persisted to disk before returning or you may lose funds."
- Persistence is **blocking by design**: `Persist` methods block sending/receiving payments until they return, to prevent state-ahead-of-storage fund loss.
- On restart with ≥1 channel, `ChannelMonitor`s must be (1) fed to the `ChannelManager` and (2) synced to chain; restoring a `ChannelManager` against stale/mismatched `ChannelMonitor`s is **unrecoverable**.
- Backup guidance: persist `ChannelMonitor`s separately from the `ChannelManager`, keep redundant/remote backups, and **never restore a ChannelManager without matching current ChannelMonitors from the same point in time**.
- Companion (LND disaster-recovery docs): restoring from a stale `channel.db` risks loss of all channel funds; the seed/aezeed recovers only on-chain funds, not channel balances.

## Relevance to e#

The mint's `[ldk]` `storage_dir` holds channel state that must be backed up continuously and atomically — not snapshotted. A naive nightly tarball of a live LDK data dir is dangerous (could capture a torn/stale state). Treat LDK persistence as the highest-risk backup domain in the whole stack.
