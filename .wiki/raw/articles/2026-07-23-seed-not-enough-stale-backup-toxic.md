---
title: "Why a seed backup is not enough — stale channel state is toxic (Optech/LND/CLN)"
source: "https://bitcoinops.org/en/topics/static-channel-backups/"
type: articles
ingested: 2026-07-23
tags: [lightning, backup, seed, stale-state, penalty, justice-transaction, scb, dataloss-protect, codex32, contrarian]
summary: "The 'just write down your words' model fails for Lightning: the seed recovers on-chain funds only, and restoring a stale channel DB/monitor makes you broadcast a revoked commitment → counterparty penalty → total channel loss. SCB is a lossy, peer-dependent last resort. Seed-splitting (codex32/SSSS) hardens the seed but is orthogonal to channel state."
credibility: high
secondary_source: "https://docs.lightning.engineering/lightning-network-tools/lnd/disaster-recovery"
---

# Why a seed backup is not enough — stale channel state is toxic

Independent + primary sources: Bitcoin Optech, LND disaster-recovery docs, CLN backup docs, LDK persistence docs. The critical caveats that reframe the whole question.

## Key findings

- **Seed ≠ channel funds.** Both CLN and LND state plainly: the seed/hsm_secret/aezeed recovers **on-chain balances only**; channels stay closed after seed-only recovery.
- **Old state is a liability, not a fallback.** Restoring a stale Lightning DB/monitor → broadcasting a **revoked** commitment → counterparty justice/penalty transaction → **loss of the entire channel**. This inverts normal backup intuition ("restore last night's snapshot" is unsafe here).
- **Hence continuous atomic persistence, not periodic backups.** Commitment state changes every payment, so a snapshot is instantly stale and missing revocation secrets. LDK enforces monitor-before-manager write ordering and per-update persistence, pausing/panicking rather than proceeding on stale state; CLN recommends real-time DB replication.
- **SCB is a lossy last resort**, not a resume: recovers only your to-us balance, force-closes all channels, loses in-flight HTLCs, requires peers to be **online + honest + not also data-lost**. Using it advertises you lost data (invites a dishonest peer to cheat with an old state). If both sides lost state or the peer vanished, funds can be unrecoverable. Relies on `option_data_loss_protect`.
- **Seed-splitting (codex32 / SLIP39-Shamir) is orthogonal.** It hardens the seed against theft/physical loss (m-of-n distribution, same 256-bit entropy) but does nothing for channel state — so it can deepen the false sense of security. A single Shamir share is no stronger than a plain BIP39 backup.

## Net posture

(a) Back up the static seed once (mnemonic/codex32/aezeed); (b) run continuous atomic state persistence/replication (LDK `storage_dir` / VSS; CLN db_write replication); (c) keep current SCBs strictly as a partial last resort. The seed backup and the channel-state backup are two different problems and both are mandatory.
