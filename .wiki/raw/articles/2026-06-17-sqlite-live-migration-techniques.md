---
title: "SQLite Live Migration Techniques"
source: https://sqlite.org/backup.html + https://sqlite.org/lang_vacuum.html + https://sqlite.org/wal.html + https://litestream.io/how-it-works/
type: article
tags: [sqlite, migration, backup, wal, litestream, replication]
ingested: 2026-06-17
quality: 5
summary: "Safe SQLite migration requires WAL checkpoint before copy. VACUUM INTO creates consistent snapshot without blocking writers. Litestream enables continuous WAL replication to reduce final cutover window to near-zero."
---

# SQLite Live Migration Techniques

## WAL Mode Critical Warning

- If a database file is separated from its WAL file, committed transactions may be lost or database may corrupt
- MUST checkpoint before copying, OR copy both `-wal` and `-shm` files atomically
- Clean shutdown flushes WAL automatically

## Option 1: VACUUM INTO (One-Shot Snapshot)

- `VACUUM INTO '/path/to/copy.db'` creates consistent, compacted copy
- Does NOT block writers during operation
- Produces a clean database file (no WAL/SHM needed)
- Requires disk space equal to database size
- CPU-intensive for large databases
- Best for: one-shot migration where you want a clean file

## Option 2: Online Backup API

- `sqlite3_backup_init/step/finish` copies incrementally
- Only holds read lock briefly during each step
- **Caveat**: External process writes cause the entire backup to restart
- May not complete under heavy write load
- Best for: incremental pre-sync before final cutover

## Option 3: Stop + Checkpoint + Copy

1. Stop the application (no more writes)
2. `PRAGMA wal_checkpoint(TRUNCATE)` — flushes WAL into main DB, truncates WAL file
3. Copy the single `.db` file (no WAL/SHM needed after truncate)
4. Start on new machine

This is the simplest and safest for a planned migration with a maintenance window.

## Option 4: Litestream (Continuous Replication)

- Continuously replicates WAL pages to remote storage (S3, SFTP, etc.)
- Intercepts SQLite's checkpoint mechanism with a long-running read transaction
- Uses "shadow WAL" staging directory for frame continuity and checksums
- Organizes replicas into generations (snapshot + WAL sequence)

### Migration Pattern with Litestream
1. Run Litestream on source, replicating to S3/NFS
2. On target machine: restore from replica (snapshot + WAL replay)
3. Gap = time since last WAL page replication (typically sub-second with async)
4. Final stop → last WAL flush → restore on target → start

### Limitations
- Does not natively support failover or hot standby
- Backup/restore tool, not a replication cluster
- Additional operational dependency

## LiteFS (Distributed SQLite)

- Consul-based lease for primary election
- Single-writer model: all writes to primary, propagated via LTX files
- Rolling checksums detect split-brain
- Migration: start replica, wait for sync, transfer lease (seconds of downtime)
- Overkill for single-machine ehash deployment, but worth noting

## Recommendation for ehash-mint Migration

For a planned migration with iroh-blobs transfer:
1. **Before cutover**: Optionally run periodic `VACUUM INTO` to pre-stage a recent copy
2. **At cutover**: Stop ehash-mint → `PRAGMA wal_checkpoint(TRUNCATE)` → copy final DB
3. **Transfer**: Use iroh-blobs (or rsync) for the ~50-100MB file
4. **Start**: Launch on new machine with clean DB copy

Expected DB transfer time for 100MB over LAN: <2 seconds. Over WAN via iroh relay: 5-30 seconds depending on bandwidth.
