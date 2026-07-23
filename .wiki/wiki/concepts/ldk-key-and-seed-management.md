---
title: "LDK Key & Seed Management"
category: concept
sources:
  - raw/repos/2026-07-23-ldk-node-entropy-seed-source.md
created: 2026-07-23
updated: 2026-07-23
tags: [ldk, ldk-node, seed, bip39, keys_seed, keysmanager, key-derivation, bdk]
aliases: [ldk seed, keys_seed, NodeEntropy, ldk keysmanager]
confidence: high
volatility: warm
verified: 2026-07-23
summary: "ldk-node uses a 64-byte wallet seed. It can be sourced from a BIP39 mnemonic (PBKDF2→64B, one-way), raw seed bytes, a keys_seed file, or auto-generated raw randomness. The 64B seed → BIP32 master xprv → BDK BIP84 on-chain wallet + a 32-byte KeysManager seed for node id and channel keys."
---

# LDK Key & Seed Management

How the Lightning Development Kit (rust-lightning + ldk-node) sources and derives node keys. Relevant to e#, whose mint embeds an ldk-node via `cdk-ldk-node`.

## Seed sourcing (ldk-node `NodeEntropy`)

Four ways to obtain the **64-byte** wallet seed (`WALLET_KEYS_SEED_LEN = 64`):

1. `from_bip39_mnemonic(mnemonic, passphrase)` → `mnemonic.to_seed()` = PBKDF2-HMAC-SHA512, 2048 rounds → 64 bytes. **One-way.**
2. `from_seed_bytes([u8; 64])` — supply raw 64 bytes directly.
3. `from_seed_path` — read a `keys_seed` file.
4. **Auto-generate** — if the `keys_seed` file is absent, `read_or_generate_seed_file` fills 64 bytes via `getrandom::fill` (raw OS entropy, mode `0400`, `sync_all`). **Not derived from words.**

`generate_entropy_mnemonic()` defaults to 24 words (256-bit). Legacy builder setters: `set_entropy_seed_path` / `set_entropy_seed_bytes` / `set_entropy_bip39_mnemonic`.

## Derivation fan-out

```
seed (64B) → Xpriv::new_master(network, seed)
  ├── BDK wallet: Bip84(xprv, External) + Bip84(xprv, Internal)   → on-chain bc1 wallet
  └── KeysManager seed = xprv.private_key.secret_bytes() (32B)
        ├── seed/0'  → node id / node secret
        ├── seed/1'  → force-close keys      ← "may be needed to claim on-chain funds"
        └── seed/2'  → cooperative-close keys
```

`KeysManager` implements `EntropySource`, `NodeSigner`, `SignerProvider` — the trait surface rust-lightning uses to derive per-channel signers.

## BIP39 recoverability

An LDK node is BIP39-word-recoverable **only if created from a mnemonic**. A randomly auto-generated `keys_seed` is raw 64-byte entropy that is not the PBKDF2 image of any phrase (and PBKDF2 is not invertible), so it can only be backed up as raw bytes. Contrast [[cln-hsm-secret-and-recovery|CLN]], which truncates the BIP39 seed to 32 bytes and can round-trip to words.

## See Also

- [[ln-node-key-backup]] — the full backup topic
- [[ldk-channel-state-persistence]] — the channel-state half
- [[cln-hsm-secret-and-recovery]] — CLN contrast
