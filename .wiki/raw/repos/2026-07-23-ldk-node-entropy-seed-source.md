---
title: "ldk-node — NodeEntropy / keys_seed source & BIP39 conversion"
source: "https://github.com/lightningdevkit/ldk-node/blob/main/src/entropy.rs"
type: repos
ingested: 2026-07-23
tags: [ldk, ldk-node, seed, bip39, entropy, keys_seed, key-derivation, backup]
summary: "ldk-node stores a 64-byte wallet seed (WALLET_KEYS_SEED_LEN=64). BIP39 mnemonics become the seed via PBKDF2-HMAC-SHA512 (one-way). Auto-generated keys_seed files are raw getrandom bytes, NOT derived from words, so they cannot be reversed into a mnemonic."
credibility: high
secondary_source: "https://docs.rs/lightning/latest/lightning/sign/struct.KeysManager.html"
---

# ldk-node — NodeEntropy / keys_seed source & BIP39 conversion

Primary source code (ldk-node `main`, rust-lightning docs.rs). Governs exactly how the embedded LDK node in e# obtains its wallet entropy, and whether that seed can be exported as BIP39 words.

## Key findings

- Seed length is **64 bytes**: `pub const WALLET_KEYS_SEED_LEN: usize = 64;` (`src/config.rs`). `NodeEntropy([u8; 64])`.
- **BIP39 → seed** (`entropy.rs`): `from_bip39_mnemonic(mnemonic, passphrase)` → `mnemonic.to_seed(passphrase)` = PBKDF2-HMAC-SHA512, 2048 rounds → 64 bytes. **One-way**: the 64-byte output cannot be reversed to the word list.
- **Auto-generated `keys_seed`** (`src/io/utils.rs` `read_or_generate_seed_file`): if the file is absent, fills 64 bytes via `getrandom::fill` — **raw OS entropy, not word-derived**. Written mode `0o400`, `create_new`, `sync_all()`. Therefore an auto-generated seed can NEVER be expressed as a BIP39 phrase.
- A recoverable 24-word phrase exists **only** if the node was initialized via `from_bip39_mnemonic` / `generate_entropy_mnemonic` (defaults to 24 words / 256-bit) and the words were saved at creation.
- Seed fan-out (`src/builder.rs`): 64-byte seed → `Xpriv::new_master(network, &seed)` → (a) **BDK on-chain wallet** with BIP84 external+change descriptors (native segwit bc1); (b) LDK `KeysManager` gets the master's 32-byte private key: `let ldk_seed_bytes: [u8;32] = xprv.private_key.secret_bytes();`.
- `KeysManager` (rust-lightning) treats the 32-byte seed as a BIP32 extended key: node id ← `seed/0'`, force-close keys ← `seed/1'`, coop-close keys ← `seed/2'`. Docs: "The two close keys may be needed to claim on-chain funds!"
- Legacy API (older ldk-node): `Builder::set_entropy_seed_path` / `set_entropy_seed_bytes([u8;64])` / `set_entropy_bip39_mnemonic(mnemonic, passphrase)`. Current cdk-ldk-node (v0.7.0) uses `set_entropy_bip39_mnemonic`.

## Relevance to e#

e#'s `create_ldk_node` (`crates/ehash-mint/src/ldk/mod.rs`) never passes a mnemonic, so ldk-node auto-generates a raw 64-byte `keys_seed` under `[ldk].storage_dir`. Confirmed live at `~/.local/share/ehash-mint/mainnet/ldk-data/keys_seed` (64 bytes). **Consequence: the existing LN node seed cannot be exported as BIP39 words — only the raw 64 bytes can be backed up.** To get a word-based backup you must initialize a node from a mnemonic (`with_seed`), which yields a *different* node identity → funds migration.
