---
title: "Core Lightning — hsm_secret, hsmtool & BIP39 recovery"
source: "https://github.com/ElementsProject/lightning/blob/master/doc/lightning-hsmtool.8.md"
type: articles
ingested: 2026-07-23
tags: [core-lightning, cln, hsm_secret, hsmtool, bip39, codex32, seed, backup, recovery]
summary: "CLN's hsm_secret is a 32-byte master secret. hsmtool generatehsm creates it FROM a BIP39 mnemonic (PBKDF2-HMAC-SHA512 truncated to first 32 bytes). Same words+passphrase reproduce it; node id and channel keys derive via HKDF-SHA256. Backing up hsm_secret recovers on-chain funds only."
credibility: high
secondary_source: "https://docs.corelightning.org/docs/backup"
---

# Core Lightning — hsm_secret, hsmtool & BIP39 recovery

Primary sources: `lightning-hsmtool(8)` man page, `tools/hsmtool.c` (v25.05), official backup docs. Establishes CLN's key model as a useful contrast to LDK's.

## Key findings

- **hsm_secret = exactly 32 bytes**, at `<lightning-dir>/<network>/hsm_secret` (default `~/.lightning/bitcoin/hsm_secret`, mode `0400`). Everything derives from it: node id + per-channel base keys via **HKDF-SHA256**, on-chain wallet via BIP32.
- **BIP39 relationship (the key contrast with LDK):** `hsmtool generatehsm` runs standard BIP39 `bip39_mnemonic_to_seed` (libwally, PBKDF2-HMAC-SHA512, optional passphrase) → 64-byte seed, then **writes only the first 32 bytes**. That truncated value *is* hsm_secret. Same words + passphrase reproduce it. Because it's a straight truncation of the BIP39 seed, CLN can round-trip: it can *emit* a mnemonic that reproduces the secret.
- `hsmtool` subcommands: `generatehsm <path> [lang seed_phrase [passphrase]]` (interactive prompts if args omitted; langs en/es/fr/it/jp/zhs/zht; ≥12 words), `checkhsm` (verify a phrase matches an existing hsm_secret via memcmp of first 32 bytes), `encrypt`/`decrypt`, `dumponchaindescriptors [--show-secrets]`, `getsecret` (v25.12+ emits a **12-word mnemonic**; feeds `lightningd --recover`), `getcodexsecret` (deprecated alias, codex32/BIP-93 on older nodes), `getemergencyrecover`, `guesstoremote`, `derivetoremote`, `getnodeid`, `makerune`.
- **Encryption at rest:** `hsmtool encrypt <path> <password>` then run `lightningd --encrypted-hsm` (prompts each startup); `hsmtool decrypt` reverses.
- **Recovery scope (official):** "Recovery of the hsm_secret is **sufficient to recover any onchain funds**" but "**necessary, but insufficient, to recover any in-channel funds**."
- Restore: `lightning-cli recover hsmsecret="word1 ... word12"`, or `lightningd --recover=<codex32secret>` (starts offline), or `hsmtool generatehsm`.

## Contrast with LDK

CLN deliberately uses only 32 of the 64 BIP39 seed bytes, so its master secret maps cleanly back to a mnemonic. LDK/ldk-node uses the full 64-byte PBKDF2 output as the seed — so an LDK node is BIP39-recoverable **only if created from a mnemonic**; a randomly-generated LDK `keys_seed` can never be turned into words. This is the crux difference for anyone wanting word-based node backups.
