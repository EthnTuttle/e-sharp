---
title: "CLN Channel-State Backup & Recovery"
category: concept
sources:
  - raw/articles/2026-07-23-cln-backup-plugins-recovery-paths.md
created: 2026-07-23
updated: 2026-07-23
tags: [core-lightning, cln, backup, db-replication, emergency-recover, static-channel-backup, dataloss-protect]
aliases: [cln backup plugin, sqlite replication, emergencyrecover, staticbackup]
confidence: high
volatility: warm
verified: 2026-07-23
summary: "CLN protects channel funds via real-time DB replication (sqlite dual-file, backup plugin via db_write hook, or PostgreSQL sync replica), plus emergency.recover/staticbackup as a peer-dependent force-close-only last resort. There is no single-seed backup for channel funds."
---

# CLN Channel-State Backup & Recovery

The channel-fund layer of Core Lightning — parallels [[ldk-channel-state-persistence|LDK's monitor persistence]].

## "No single-seed backup for channel funds"

The [[cln-hsm-secret-and-recovery|hsm_secret]] recovers on-chain funds only. Channel funds need continuous DB replication; snapshots are discouraged (penalty mechanism → any lost state = lost funds).

## Four DB backup tiers

1. **sqlite dual-file replication** (built-in, sqlite backend, v0.10.2+): `--wallet=sqlite3://<main>:<backup>` — all updates written to both; one replica; unencrypted; NFSv4 target.
2. **`backup` plugin** (lightningd/plugins): SQLite3-only, `db_write` hook (never misses an update). `backup-cli init/restore`, `file://` or `socket:` backend, `lightning-cli backup-compact`.
3. **PostgreSQL** sync-replicated cluster: `--wallet=postgres://...`.
4. **Plain file copy** ("#reckless"): can't recover channels lacking `option_dataloss_protect` or opened after the copy.

Litestream is **deprecated** (crashes) — use sqlite dual-file.

## Static channel backup (last resort)

- `emergency.recover` in `$LIGHTNINGDIR`, **updated on every channel open**.
- `staticbackup` RPC → per-channel SCB (TLV); `recoverchannel` (scb array) / `emergencyrecover` force peers to close so you sweep on-chain. Peer-dependent, force-close-only, partial.
- `option_dataloss_protect` (default on modern channels) lets the peer send enough to sweep; without it, stale-state recovery = full revocation. `hsmtool guesstoremote` sweeps a peer's unilateral close under `option_static_remotekey`.

## See Also

- [[ln-node-key-backup]] · [[cln-hsm-secret-and-recovery]] · [[ldk-channel-state-persistence]] · [[seed-backup-is-not-enough]]
