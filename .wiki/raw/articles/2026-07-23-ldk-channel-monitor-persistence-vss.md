---
title: "LDK — ChannelMonitor persistence, KVStore backends & VSS remote backup"
source: "https://docs.rs/lightning/latest/lightning/chain/chainmonitor/trait.Persist.html"
type: articles
ingested: 2026-07-23
tags: [ldk, ldk-node, channel-monitor, persist, kvstore, vss, backup, fund-loss, disaster-recovery]
summary: "The seed does not recover channel balances. LDK requires continuous atomic persistence of ChannelMonitors via the Persist/KVStore traits. Backends: SqliteStore (default), FilesystemStore, VSS (remote, client-side-encrypted). Stale monitors = penalty/total loss; the monitor (not manager) is the source of truth."
credibility: high
secondary_source: "https://github.com/lightningdevkit/vss-server"
---

# LDK — ChannelMonitor persistence, KVStore backends & VSS remote backup

Primary: docs.rs/lightning traits, ldk-node Builder, vss-server repo. This is the layer BEYOND the seed — what actually protects channel funds.

## Key findings

- **`Persist` trait** (`chain::chainmonitor`): `persist_new_channel`, `update_persisted_channel`, `archive_persisted_channel`. Every new monitor and every update MUST be durably written before returning, or funds are at risk. Persistence is blocking by design.
- **Monitor is the source of truth.** `ChannelManagerReadArgs` restore rule: if the deserialized manager is stale relative to a monitor, affected channels are **force-closed from monitor state with no loss** (modulo fees). A stale *manager* is safe; a stale *monitor* is catastrophic.
- **Stale monitor = total loss.** Monitors hold revocation secrets + latest commitment. Broadcasting a revoked commitment lets the counterparty take all channel funds via the penalty/justice mechanism. "You MUST ensure that no ChannelMonitors for a given channel anywhere contain out-of-date information."
- **`KVStore` trait** (3-level namespaced: primary/secondary/key) is the generic backend. `MonitorUpdatingPersister` writes full monitors + numbered diff updates; recovery replays updates until `NotFound`; `cleanup_stale_updates` + a prepended sentinel guard against operating on stale state.
- **ldk-node backends:** `build()` → **SqliteStore** (default); `build_with_fs_store()` → FilesystemStore; `build_with_store(Arc<DynStore>)` → custom; `build_with_vss_store*(...)` → **VSS** remote. Storage holds ChannelManager, ChannelMonitors+updates, NetworkGraph, Scorer, OutputSweeper, on-chain wallet DB.
- **VSS** (`lightningdevkit/vss-server`): versioned/timestamp-ordered KV store (default PostgreSQL, gRPC, JWT/signature auth), **client-side encrypted** (server never sees plaintext) — non-custodial remote backup for monitor state. Marked alpha; unrecoverable remote-persist failure can panic LDK.
- LDK has **no branded "Static Channel Backup"** (that's LND terminology). Its equivalent recovery is continuous monitor persistence + BOLT data-loss-protection (peer force-closes so you sweep via seed-derived keys).
- `ChannelMonitorUpdateStatus` = `Completed | InProgress | UnrecoverableError`; `InProgress` (async/VSS) freezes the channel until `channel_monitor_updated` is called; `UnrecoverableError` panics.

## Relevance to e#

e#'s LDK node persists to `[ldk].storage_dir` (default SqliteStore under `ldk-data/`). This directory — not the seed — is what holds recoverable channel funds and must be backed up **continuously and atomically**, never as a stale nightly snapshot. VSS is the path to safe remote/off-box backup if e# ever needs it.
