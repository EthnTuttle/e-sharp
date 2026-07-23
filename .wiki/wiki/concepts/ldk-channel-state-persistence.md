---
title: "LDK Channel-State Persistence & VSS"
category: concept
sources:
  - raw/articles/2026-07-23-ldk-channel-monitor-persistence-vss.md
created: 2026-07-23
updated: 2026-07-23
tags: [ldk, ldk-node, channel-monitor, persist, kvstore, vss, backup, fund-loss]
aliases: [ldk persist, channelmonitor backup, vss, ldk kvstore]
confidence: high
volatility: warm
verified: 2026-07-23
summary: "LDK protects channel funds via continuous atomic persistence of ChannelMonitors through the Persist/KVStore traits. Backends: SqliteStore (default), FilesystemStore, VSS (remote, client-side-encrypted). The monitor is the source of truth; a stale monitor causes penalty loss, a stale manager force-closes safely."
---

# LDK Channel-State Persistence & VSS

The channel-fund-protecting layer of LDK — what the [[ldk-key-and-seed-management|seed]] cannot recover.

## Persist / KVStore

- **`Persist` trait**: `persist_new_channel`, `update_persisted_channel`, `archive_persisted_channel`. Every monitor and every update MUST be durably written before returning (blocking by design).
- **`KVStore`** (namespaced primary/secondary/key) is the generic backend. `MonitorUpdatingPersister` stores full monitors + numbered diff updates; recovery replays updates until `NotFound`; sentinel bytes + `cleanup_stale_updates` guard against stale state.
- `ChannelMonitorUpdateStatus` = `Completed | InProgress | UnrecoverableError`. `InProgress` (async/VSS) freezes the channel until `channel_monitor_updated`; `UnrecoverableError` panics.

## Monitor is the source of truth

On restart via `ChannelManagerReadArgs`: a **stale manager** relative to a monitor → affected channels force-close from monitor state with **no loss** (modulo fees). A **stale monitor** → broadcasting a revoked commitment → counterparty penalty → **total channel loss**. See [[seed-backup-is-not-enough]].

## Backends (ldk-node)

- `build()` → **SqliteStore** (default)
- `build_with_fs_store()` → FilesystemStore
- `build_with_store(Arc<DynStore>)` → custom
- `build_with_vss_store*(...)` → **VSS**: versioned/timestamp-ordered remote KV (PostgreSQL, gRPC, JWT/signature auth), **client-side encrypted** (non-custodial). Alpha; unrecoverable remote-persist failure can panic.

Storage holds ChannelManager, ChannelMonitors+updates, NetworkGraph, Scorer, OutputSweeper, on-chain wallet DB. LDK has no branded "SCB"; its recovery equivalent is monitor persistence + BOLT data-loss-protection.

## e# relevance

e#'s LDK node persists to `[ldk].storage_dir` (SqliteStore under `ldk-data/`). That directory must be backed up **continuously and atomically** — see [[stateful-data-backups-and-custody]]. VSS is the off-box path if needed.

## See Also

- [[ln-node-key-backup]] · [[cln-channel-state-backup]] · [[stateful-data-backups-and-custody]] · [[seed-backup-is-not-enough]]
