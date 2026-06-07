---
title: "bip322 (rust-bitcoin) — canonical Rust BIP-322 + BIP-137 crate"
source: "https://github.com/rust-bitcoin/bip322"
type: repos
ingested: 2026-05-28
tags: [rust, bip322, bip137, rust-bitcoin, signing, ocean]
summary: "Canonical Rust BIP-322 crate under the rust-bitcoin org. Supports P2TR/P2WPKH/P2SH-P2WPKH and all four signature variants (Simple, Full, PoF, Legacy/BIP-137). Single crate covers OCEAN's 'BIP-322 or legacy' acceptance."
credibility: high
secondary_source: "https://docs.rs/bip322"
---

# bip322 (rust-bitcoin) — canonical Rust BIP-322 crate

Canonical implementation under the rust-bitcoin org. Path: **bip322**.

## Key findings

- Latest release **0.0.10 (Sept 2025)**, actively maintained alongside `rust-bitcoin`, `secp256k1`, `bdk`.
- Supports **P2TR, P2WPKH, P2SH-P2WPKH** single-sig addresses — covers modern address types.
- Implements **all four BIP-322 variants**: Simple, Full, Full proof-of-funds, Legacy (BIP-137) — one crate covers OCEAN's "BIP-322 or legacy" acceptance.
- Integrates with rust-bitcoin types directly (`Address`, `Witness`) — composes cleanly with `ldk-node` / `cdk-ldk-node`.

## API surface (docs.rs)

```rust
// String-based helpers (the shortcut path):
sign_simple_encoded(address: &str, message: &str, wif_private_key: &str) -> Result<String, Error>
sign_full_encoded(...)   verify_simple_encoded(...)   verify_full_encoded(...)

// rust-bitcoin native API:
sign_simple(address: &Address, message: &[u8], secret_key) -> Result<Witness, Error>
sign_full(...)   verify_simple(...)   verify_full(...)
```

Internal helpers exposed: `create_to_spend()`, `create_to_sign()`, `tagged_hash()`, `create_message_signature_p2wpkh()`, `create_message_signature_taproot()` — useful if signing through LDK's signer trait rather than raw WIF.

## Relevance to e#

The drop-in choice for the OCEAN registration flow. `sign_simple_encoded` produces an Electrum-compatible base64 string suitable for pasting into OCEAN's dashboard. The native API is needed if the signing key lives behind an opaque signer (see [[bip-322-signing-for-ocean]] for the LDK signer gap).
