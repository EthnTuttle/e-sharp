---
title: "Backing Up Lightning Node Keys — LDK & Core Lightning"
category: topic
sources:
  - raw/repos/2026-07-23-ldk-node-entropy-seed-source.md
  - raw/articles/2026-07-23-cln-hsm-secret-hsmtool.md
  - raw/articles/2026-07-23-ldk-channel-monitor-persistence-vss.md
  - raw/articles/2026-07-23-cln-backup-plugins-recovery-paths.md
  - raw/articles/2026-07-23-seed-not-enough-stale-backup-toxic.md
created: 2026-07-23
updated: 2026-07-23
tags: [ldk, core-lightning, seed, bip39, backup, key-custody, disaster-recovery, hsm_secret, keys_seed, vss]
aliases: [ln key backup, lightning seed backup, bip39 node backup]
confidence: high
volatility: warm
verified: 2026-07-23
summary: "How LDK and Core Lightning source, store, and back up node keys, and whether a BIP39 mnemonic backup is possible. CLN truncates a BIP39 seed to 32 bytes for hsm_secret (cleanly round-trips to words); LDK/ldk-node uses the full 64-byte PBKDF2 seed and auto-generates raw random keys_seed files that CANNOT be reversed to words unless the node was created from a mnemonic. In both, the seed recovers on-chain funds only — channel funds require continuous atomic state persistence."
---

# Backing Up Lightning Node Keys — LDK & Core Lightning

> The central answer: a Lightning node has **two independent secrets with two different backup stories**. The seed/master-key protects on-chain funds and node identity — and is (sometimes) BIP39-expressible. Channel funds are protected by *continuously persisted channel state*, which no seed can reconstruct. Getting this wrong loses money.

## The two layers

| Layer | What it is | Backup mechanism | BIP39-able? |
|---|---|---|---|
| **Master seed / node key** | Node identity + on-chain HD wallet + channel base keys | One-time seed backup | Depends on implementation (see below) |
| **Channel state** | Per-update commitment + revocation secrets | Continuous atomic persistence/replication | No — not a seed concept |

The seed is a *one-time, static* backup. Channel state changes **every payment** and must be persisted continuously — a stale copy is actively dangerous ([[seed-backup-is-not-enough|why]]).

## LDK / ldk-node key model

- Seed length is **64 bytes** (`WALLET_KEYS_SEED_LEN = 64`), stored in a `keys_seed` file under the node's `storage_dir` (mode `0400`).
- **BIP39 → seed** is `Mnemonic::to_seed(passphrase)` = PBKDF2-HMAC-SHA512, 2048 rounds → 64 bytes. This is **one-way**.
- **The catch:** if no mnemonic is supplied, ldk-node auto-generates the `keys_seed` as **64 raw `getrandom` bytes — not derived from any word list**. Such a seed can **never** be turned into a BIP39 phrase. A recoverable mnemonic exists *only* if the node was initialized via `from_bip39_mnemonic` / `set_entropy_bip39_mnemonic` (defaults to 24 words) and the words were saved at creation.
- Seed → `Xpriv::new_master` → (a) BDK on-chain wallet (BIP84 native segwit), (b) `KeysManager` (master's 32-byte privkey): node id = `seed/0'`, close keys = `seed/1'`/`seed/2'`.
- See [[ldk-key-and-seed-management]].

## Core Lightning key model

- **hsm_secret = 32 bytes** at `<lightning-dir>/<network>/hsm_secret`.
- **BIP39 → hsm_secret:** `hsmtool generatehsm` runs the standard BIP39 seed derivation and **writes only the first 32 bytes**. Same words+passphrase reproduce it, and CLN can *emit* a mnemonic from an existing secret (`hsmtool getsecret` → 12 words on v25.12+; codex32 on older). So CLN round-trips cleanly between words and the master secret.
- Node id + channel base keys derive via HKDF-SHA256; on-chain wallet via BIP32.
- Encryption at rest: `hsmtool encrypt` + `lightningd --encrypted-hsm`.
- See [[cln-hsm-secret-and-recovery]].

## The decisive contrast

Both implementations derive a BIP39 seed the same way (PBKDF2 → 64 bytes). The difference:

- **CLN keeps 32 of those 64 bytes** as its master secret → the mnemonic deterministically reproduces hsm_secret → **word-based backup always works, and CLN will even print the words for an existing node.**
- **LDK keeps the full 64 bytes** as the seed. A from-mnemonic node is word-recoverable; a **randomly-generated `keys_seed` is not** — its raw entropy is not the PBKDF2 output of any phrase, and the PBKDF2 function is not invertible anyway.

**Practical rule:** if you want a BIP39-word backup of an LDK node, you must **create it from a mnemonic up front**. You cannot retrofit words onto an existing random `keys_seed` — only back up its raw 64 bytes.

## What the seed does and does NOT recover

- **Recovers:** on-chain wallet funds, node identity, and the keys to sweep outputs from channel *closes*.
- **Does NOT recover:** live channel balances / in-flight HTLCs. Those need current channel state.

## Channel-state backup (the other half)

- **LDK:** persist `ChannelMonitor`s via the `Persist`/`KVStore` traits — SqliteStore (default), FilesystemStore, or **VSS** (remote, client-side-encrypted). The monitor is the source of truth; a stale manager force-closes safely, a stale monitor causes penalty loss. See [[ldk-channel-state-persistence]] and [[stateful-data-backups-and-custody|Stateful Data, Backups & Key Custody]].
- **CLN:** real-time DB replication — sqlite dual-file (`--wallet=sqlite3://main:backup`), the `backup` plugin (`db_write` hook), or PostgreSQL sync replica; plus `emergency.recover`/`staticbackup` as a peer-dependent last resort. See [[cln-channel-state-backup]].

## Recommended backup posture

1. **Back up the master seed once.** CLN: store the 12/24-word mnemonic (optionally codex32/Shamir-split). LDK: if created from a mnemonic, store the words; otherwise back up the raw `keys_seed` bytes (hex/encrypted).
2. **Continuously persist channel state** — never a stale nightly snapshot. LDK `storage_dir`/VSS; CLN db_write replication.
3. **Keep current static channel backups** (CLN `emergency.recover` on every open) strictly as a partial last resort.

## See Also

- [[ldk-key-and-seed-management]] — LDK seed sourcing & derivation detail
- [[cln-hsm-secret-and-recovery]] — CLN hsm_secret & hsmtool detail
- [[seed-backup-is-not-enough]] — why stale channel state is toxic
- [[stateful-data-backups-and-custody]] — the e# stack's three loss domains
- [[bitcoin-lightning-mint-operations]] — mint operational context
