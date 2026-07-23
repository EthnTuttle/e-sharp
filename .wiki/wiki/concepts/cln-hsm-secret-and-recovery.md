---
title: "CLN hsm_secret & Recovery"
category: concept
sources:
  - raw/articles/2026-07-23-cln-hsm-secret-hsmtool.md
  - raw/articles/2026-07-23-cln-backup-plugins-recovery-paths.md
created: 2026-07-23
updated: 2026-07-23
tags: [core-lightning, cln, hsm_secret, hsmtool, bip39, codex32, recovery]
aliases: [hsm_secret, hsmtool, cln seed]
confidence: high
volatility: warm
verified: 2026-07-23
summary: "CLN's master secret is a 32-byte hsm_secret at <lightning-dir>/<network>/hsm_secret. hsmtool generatehsm derives it from a BIP39 mnemonic by taking the first 32 bytes of the standard BIP39 seed, so words round-trip cleanly; getsecret emits a 12-word mnemonic. hsm_secret recovers on-chain funds only."
---

# CLN hsm_secret & Recovery

Core Lightning's key model — a clean contrast to [[ldk-key-and-seed-management|LDK]] for BIP39 backup.

## hsm_secret

- **32 bytes**, at `<lightning-dir>/<network>/hsm_secret` (default `~/.lightning/bitcoin/hsm_secret`, mode `0400`).
- Derives: node id + per-channel base keys via **HKDF-SHA256**; on-chain wallet via BIP32.

## BIP39 relationship (round-trips)

`hsmtool generatehsm` runs standard BIP39 `bip39_mnemonic_to_seed` (libwally, PBKDF2-HMAC-SHA512, optional passphrase) → 64-byte seed, then **writes only the first 32 bytes** = hsm_secret. Consequences:

- Same words + passphrase always reproduce the same hsm_secret.
- CLN can **emit** a mnemonic for an existing node: `hsmtool getsecret <path>` → 12 words (v25.12+); `getcodexsecret` (deprecated) → codex32/BIP-93 on older nodes.
- `hsmtool checkhsm` verifies a phrase matches an existing secret (memcmp of first 32 bytes).

Because it's a truncation of the BIP39 seed, CLN is **always** word-backup-able — unlike a randomly-generated LDK `keys_seed`.

## Encryption & tooling

- `hsmtool encrypt <path> <password>` + `lightningd --encrypted-hsm` (prompts each startup); `hsmtool decrypt` reverses.
- Other subcommands: `dumponchaindescriptors [--show-secrets]`, `guesstoremote`, `derivetoremote`, `getnodeid`, `getemergencyrecover`, `makerune`.

## Recovery scope

- **Sufficient** to recover on-chain funds. **Necessary but insufficient** for in-channel funds.
- Restore: `lightning-cli recover hsmsecret="w1 ... w12"`, or `lightningd --recover=<codex32secret>`, or `hsmtool generatehsm`.
- Channel funds need the DB / SCB — see [[cln-channel-state-backup]].

## See Also

- [[ln-node-key-backup]] — the full backup topic
- [[cln-channel-state-backup]] — DB replication & emergency recovery
- [[ldk-key-and-seed-management]] — LDK contrast
