---
title: "LDK Node State Migration Safety"
source: https://docs.rs/lightning/latest/lightning/util/persist/index.html + https://docs.rs/lightning/latest/lightning/ln/channelmanager/struct.ChannelManager.html + https://docs.rs/ldk-node/latest/ldk_node/struct.Node.html
type: article
tags: [ldk, lightning, migration, persistence, safety, channels]
ingested: 2026-06-17
quality: 5
summary: "LDK provides migrate_kv_store_data() for state transfer. Critical safety rule: ChannelMonitors MUST be fresh (stale = fund loss risk). Safe procedure: Node::stop() → copy → start. Under 1 hour is well within HTLC timeout safety."
---

# LDK Node State Migration Safety

## Persistence Architecture

- `MigratableKVStore` trait extends `KVStore` with `list_all_keys()` for exhaustive enumeration
- Built-in `migrate_kv_store_data()` function for transferring all state between storage backends
- Key namespaces: ChannelManager at `("", "", "manager")`, monitors at `("monitors", "", <id>)`, monitor updates at `("monitor_updates", <id>, <update_id>)`
- ldk-node uses SQLite (rusqlite) as its storage backend
- `MonitorUpdatingPersister` handles both full monitor snapshots and incremental `ChannelMonitorUpdate` deltas

## Critical Safety Invariants

### Ordering Rule
ChannelMonitors MUST be durably persisted **before** ChannelManager. Each `ChannelMonitorUpdate` must be written synchronously and durably before returning from `watch_channel`/`update_channel`.

### Stale State Rules
| Scenario | Result |
|----------|--------|
| Stale ChannelManager + fresh monitors | **SAFE** — channels force-close, no fund loss |
| Fresh ChannelManager + stale monitors | **DANGEROUS** — counterparty can broadcast revoked commitment, node lacks revocation key |
| Two nodes running same state | **CATASTROPHIC** — both broadcast conflicting commitments, both get penalized |

### Never Restart the Old Node
Running two instances with the same channel state causes both to broadcast conflicting commitment transactions, resulting in penalty/loss.

## Safe Migration Procedure

1. **Pre-migration**: Ensure no pending inbound HTLCs close to timeout
2. **Stop the node**: Call `Node::stop()` — triggers graceful shutdown (disconnects peers, stops background tasks, waits on background processor)
3. **Wait for full exit**: All background tasks must join
4. **Copy data directory**: SQLite DB is safe to copy after clean shutdown (WAL flushed). Use `sqlite3 .backup` or file copy.
5. **Start on new machine**: LDK deserializes ChannelManager + ChannelMonitors. If CM slightly behind monitors → force-close, no fund loss.
6. **NEVER start old node again**

## HTLC Timeout Safety Window

- Typical `cltv_expiry_delta`: 40-144 blocks (~7-24 hours on mainnet)
- Maximum HTLC CLTV: 2016 blocks (~2 weeks) by convention
- Migration under 1 hour is extremely safe for all pending HTLCs
- If HTLCs pending during downtime: they timeout on-chain, sender retries, no funds lost by routing node

## ldk-node Shutdown Sequence

`Node::stop()` performs:
1. Signal stop to all tasks
2. Abort cancellable tasks
3. Disconnect all peers
4. Wait on background tasks (final persistence cycles)
5. Stop chain sources
6. Stop background processor

After `stop()`: API methods return `Error::NotRunning`. No explicit "flush all pending writes" — relies on background processor completing final cycles.

## Migration Target Duration

- **Ideal**: Under 5 minutes (well within any HTLC safety margin)
- **Maximum safe**: Under 1 hour (covers even short cltv_expiry_delta)
- **Never exceed**: 7 hours (minimum cltv_expiry_delta of 40 blocks)
