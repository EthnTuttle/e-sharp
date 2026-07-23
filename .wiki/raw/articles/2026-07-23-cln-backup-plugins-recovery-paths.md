---
title: "Core Lightning — DB replication, backup plugin & emergency recovery paths"
source: "https://github.com/ElementsProject/lightning/blob/master/doc/beginners-guide/backup-and-recovery/advanced-db-backup.md"
type: articles
ingested: 2026-07-23
tags: [core-lightning, cln, backup, db-replication, emergency-recover, static-channel-backup, recovery, dataloss-protect]
summary: "CLN offers four DB backup tiers (sqlite dual-file replication, backup plugin via db_write hook, PostgreSQL sync replica, discouraged file copy) plus SCB/emergencyrecover as a peer-dependent last resort. There is no single-seed backup for channel funds; real-time replication is the recommended approach."
credibility: high
secondary_source: "https://github.com/lightningd/plugins/blob/master/backup/README.md"
---

# Core Lightning — DB replication, backup plugin & emergency recovery paths

Primary: CLN backup/recovery beginner guides, RPC schemas, backup plugin README. The channel-state layer for CLN (parallels LDK's monitor persistence).

## Key findings

- **"There is no single-seed backup for funds locked in channels."** Recommended: real-time DB replication via the `db_write` hook. Snapshot backups discouraged (penalty mechanism → any lost state = lost funds).
- **Four DB backup tiers:**
  1. **sqlite3 dual-file replication** (built-in, sqlite backend, v0.10.2+): `--wallet=sqlite3://<main>:<backup>` — all updates written to both files; one replica; not encrypted; NFSv4 target recommended; PostgreSQL not supported.
  2. **`backup` plugin** (lightningd/plugins): SQLite3-only, uses `db_write` hook (never misses an update). `backup-cli init --lightning-dir <dir> file:///mnt/.../file.bkp`; `file://` or remote `socket:` backend; `lightning-cli backup-compact`; restore via `backup-cli restore`.
  3. **PostgreSQL** cluster with synchronous replication: `--wallet=postgres://user:pass@host:port/db`.
  4. **Plain file copy** ("#reckless"): can't recover channels lacking `option_dataloss_protect` or opened after the copy; `cp` on a live DB risks corruption.
- **Litestream is DEPRECATED** (caused crashes; issue #4857) — use sqlite dual-file instead.
- **Static Channel Backup / emergency recovery** (last resort, peer-dependent, force-close-only):
  - `emergency.recover` file in `$LIGHTNINGDIR`, **updated on every channel open** → re-back-up each open.
  - `staticbackup` RPC returns per-channel SCB (TLV); `recoverchannel` takes an `scb` array and forces peers to close so you sweep on-chain.
  - `emergencyrecover` reads `emergency.recover`, reconnects peers, forces force-closes; node auto-sweeps.
- **`option_dataloss_protect`**: without it a node recovering from stale state has channel funds fully revoked by the peer (penalty); with it (default on modern channels) the peer sends enough to sweep. `hsmtool guesstoremote` recovers funds from a peer's unilateral close under `option_static_remotekey`.
- **Recovery paths:** full DB restore (normal restart, keeps channels if latest) vs SCB/`emergencyrecover` (force-close-only, partial, needs peers online+honest).

## Relevance to e#

Mirrors the LDK story: hsm_secret/seed ≈ on-chain only; channel funds need continuous DB replication. If e# ever adds a CLN-backed rail, the `db_write`-hook backup plugin or sqlite dual-file replication are the analogues of persisting the LDK `storage_dir`.
