---
title: "Stateful Data, Backups & Key Custody"
category: concept
sources:
  - raw/articles/2026-05-27-ldk-channelmanager-persistence.md
  - raw/articles/2026-05-27-optech-static-channel-backups.md
  - raw/repos/2026-05-27-cdk-mintd-deployment.md
  - raw/articles/2026-05-27-bitcoin-core-systemd-init.md
created: 2026-05-27
updated: 2026-05-27
tags: [backups, disaster-recovery, sqlite, ldk, channel-state, key-custody, fund-loss]
aliases: [ehash backups, channel state backup, mint disaster recovery]
confidence: high
volatility: cold
verified: 2026-05-27
summary: "The e# stack has three distinct data-loss domains with different backup strategies: bitcoind state (rederivable), the CDK SQLite keyset DB (non-rederivable, lost = broken tokens), and the LDK channel state (non-rederivable, lost = lost funds). LDK is the sharpest edge — continuous atomic persistence, not nightly snapshots."
---

# Stateful Data, Backups & Key Custody

> For a custodial mint, "what happens if the disk dies" is the central operational question. The e# stack splits into **three loss domains** that demand three different strategies. Getting this wrong doesn't degrade service — it loses money or breaks outstanding tokens.

## Three loss domains

| Domain | Rederivable? | Loss consequence | Strategy |
|---|---|---|---|
| **bitcoind chainstate** | Yes (resync) | Time only | Cheapest; pruning viable unless `txindex` needed (mutually exclusive) |
| **CDK SQLite keyset DB** | No | Broken/unredeemable tokens, lost lifecycle state | Consistent backups; postgres for production |
| **LDK channel state** (`storage_dir`) | No | **Lost channel funds** | Continuous, atomic, redundant persistence |

bitcoind is the forgiving one — losing it costs a resync, not money. The other two are non-rederivable.

## The CDK SQLite keyset DB

This holds keyset-lifecycle state and is tied to the mint seed; losing it can strand outstanding ehash tokens. Two rules from CDK: **back up the DB before any upgrade**, and treat **keyset rotation as a guarded operation** (rotating while tokens are outstanding is a correctness hazard). For backup hygiene on a live, WAL-mode SQLite database, do **not** copy the file with `cp` while the daemon runs — use `sqlite3 .backup` or `VACUUM INTO` to get a consistent snapshot, then encrypt the snapshot. CDK's production guidance to prefer **postgres over sqlite** also buys better online-backup tooling (see [[bitcoin-lightning-mint-operations|Bitcoin/Lightning/Mint Operations]] ([Bitcoin/Lightning/Mint Operations](../concepts/bitcoin-lightning-mint-operations.md))).

> Gap: the research did not surface a single authoritative source on safe live-SQLite (`.backup`/WAL) copying — flagged as a follow-up.

## The LDK channel state — the sharpest edge

Lightning channel state is fundamentally different from a database you can snapshot nightly:

- LDK's `Persist` trait requires `ChannelMonitor`s to be **durably written before the call returns**; persistence is **blocking** to keep storage ahead of channel state.
- **Restoring a `ChannelManager` against stale monitors is unrecoverable.** A naive nightly tarball of a live `storage_dir` is dangerous — it can capture a torn or stale state that is *worse than no backup*.
- **Static Channel Backups (SCBs)** are a last resort, not a strategy: they only store channel *config*, change only on open/close, and **cannot capture live balance**. Recovery via SCB relies on peer honesty and signals weakness (inviting old-state theft attempts). If both peers lose state, SCBs recover nothing.

The correct posture: redundant, real-time `ChannelMonitor` persistence (ideally to a separate device/remote), persisted **separately** from the `ChannelManager`, never a point-in-time copy of a running node.

## Key custody overlaps backups

Losing the `mint_seed`, the Noise authority key, or LDK keys is itself a loss event. Custody (keep them out of the world-readable store) and recoverability (keep encrypted backups of them) are the same problem viewed twice — see [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md)).

## See Also

- [[ln-node-key-backup|Backing Up Lightning Node Keys]] ([Backing Up Lightning Node Keys](../topics/ln-node-key-backup.md)) — LDK vs CLN seed/key backup mechanisms & BIP39 recoverability
- [[seed-backup-is-not-enough|Why a Seed Backup Is Not Enough]] ([Why a Seed Backup Is Not Enough](../concepts/seed-backup-is-not-enough.md)) — stale channel state is toxic
- [[bitcoin-lightning-mint-operations|Bitcoin/Lightning/Mint Operations]] ([Bitcoin/Lightning/Mint Operations](../concepts/bitcoin-lightning-mint-operations.md)) — running the services whose data this protects
- [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md)) — seed/key custody as a loss domain
- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md))

## Sources

- [LDK ChannelManager & persistence](../../raw/articles/2026-05-27-ldk-channelmanager-persistence.md) — blocking persistence, never-restore-stale rule
- [Static Channel Backups (Optech)](../../raw/articles/2026-05-27-optech-static-channel-backups.md) — why SCBs don't capture balance
- [CDK cdk-mintd deployment](../../raw/repos/2026-05-27-cdk-mintd-deployment.md) — back-up-before-upgrade, postgres-over-sqlite, keyset rotation
- [Bitcoin Core doc/init.md](../../raw/articles/2026-05-27-bitcoin-core-systemd-init.md) — bitcoind state is rederivable (pruning vs txindex)
