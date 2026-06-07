---
title: "BIP-322 Signing in Rust for OCEAN Registration"
category: concept
sources:
  - raw/repos/2026-05-28-bip322-rust-bitcoin-crate.md
  - raw/articles/2026-05-28-bip322-specification.md
  - raw/articles/2026-05-28-bip322-ldk-node-signing-gap.md
  - raw/articles/2026-05-28-bip322-ocean-registration-message.md
created: 2026-05-28
updated: 2026-05-28
tags: [bip322, bip137, ocean, signing, rust, ldk-node, integration-gap]
aliases: [bip-322, ocean registration, message signing]
confidence: high
volatility: warm
verified: 2026-05-28
summary: "OCEAN registration requires signing a fixed-template message with a Bitcoin address. The bip322 rust-bitcoin crate covers both BIP-322 and legacy BIP-137 in one dep, but ldk-node does NOT expose its on-chain wallet's signer — two viable paths: an upstream PR or a side-channel signing seed."
---

# BIP-322 Signing in Rust for OCEAN Registration

> Receiving OCEAN payouts (the BOLT12 path) requires more than just exposing the offer: OCEAN binds the offer to a Bitcoin address via a signed message. This concept covers the spec, the canonical Rust crate, and a real integration gap in `ldk-node` that the e# mint has to work around.

## What OCEAN asks for

OCEAN's dashboard generates the literal template:

```
Configure OCEAN payout to <BOLT12 offer> at block <height>
```

The miner signs this externally with the private key of a Bitcoin address registered with the pool, then pastes the signature back into the dashboard. OCEAN accepts **either BIP-322 or legacy (BIP-137)** signatures, formatted as **base64**. The dashboard references Electrum-produced signatures — i.e. **BIP-322 simple base64** is the safe default for modern (segwit/taproot) addresses. The block-height field makes signatures non-replayable across re-registrations.

## The Rust crate

[`bip322`](https://github.com/rust-bitcoin/bip322) (rust-bitcoin org, v0.0.10 Sept 2025) is the canonical choice. It:

- Implements **all four BIP-322 variants** (Simple, Full, Proof of Funds, Legacy BIP-137) — one crate covers OCEAN's "BIP-322 or legacy" stance.
- Supports **P2TR, P2WPKH, P2SH-P2WPKH** addresses.
- Integrates with rust-bitcoin types directly (composes with what `ldk-node` / `cdk-ldk-node` already use).

The convenient string-API:

```rust
let sig = bip322::sign_simple_encoded(&address_str, &message, &wif)?;
// sig is base64, ready to paste into OCEAN's dashboard
```

A rust-bitcoin-native API (`sign_simple(&Address, &[u8], secret_key) -> Witness`) is also available for cases where the signing key lives behind an opaque signer trait.

## The integration gap: ldk-node has no usable signer

This is the load-bearing finding. **`ldk-node`'s public API does not expose what BIP-322 needs:**

| ldk-node surface | What it offers | Why it can't sign for OCEAN |
|---|---|---|
| `Node::sign_message` | Signs with the LDK node identity key in LDK's own format | Not BIP-322, not bound to a Bitcoin address |
| `OnchainPayment::new_address` | Generates a Bitcoin address | No corresponding signing API |
| BDK wallet (internal) | Has descriptors + keys; can sign PSBTs | Not exposed — no escape hatch |

Two viable paths from here:

1. **Upstream PR**: add `OnchainPayment::sign_bip322(address, message)` that delegates to the embedded BDK wallet's signer. BIP-322 full format is essentially a PSBT over the synthetic `to_sign` tx, so BDK can produce it. This is the right long-term fix and a clean upstream contribution.
2. **Side-channel signing seed**: the mint holds its own BIP-32 seed (separate from LDK's wallet), derives an on-chain address, registers *that* address with OCEAN, and signs with `bip322::sign_simple_encoded(addr, msg, wif)`. Shippable today. The OCEAN-registered address is the **signing identity**, not necessarily a payout-receiving address — OCEAN binds the offer to whatever address the miner controls and can sign with, so the on-chain address ldk-node generates can stay separate. (Verify with OCEAN that this split is acceptable in their model.)

## Key custody

The side-channel seed is itself sensitive — it must not land in `/nix/store`. Deliver it through the same path as the rest of the mint's secrets ([[secrets-management]] ([Secrets Management](../concepts/secrets-management.md))): sops-nix-decrypted file via `LoadCredential=` or `EnvironmentFile=`.

## See Also

- [[bolt12-vs-lnurl-receive-rails|BOLT12 vs LNURL Receive Rails]] ([BOLT12 vs LNURL Receive Rails](../concepts/bolt12-vs-lnurl-receive-rails.md)) — why OCEAN matters as the BOLT12 path
- [[mining-pool-ln-payout-flows|Mining-Pool LN Payout Flows]] ([Mining-Pool LN Payout Flows](../concepts/mining-pool-ln-payout-flows.md)) — the broader OCEAN flow this slots into
- [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md)) — custody of the side-channel signing seed
- [[bitcoin-lightning-mint-operations|Bitcoin/Lightning/Mint Operations]] ([Bitcoin/Lightning/Mint Operations](../concepts/bitcoin-lightning-mint-operations.md))
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [bip322 (rust-bitcoin) crate](../../raw/repos/2026-05-28-bip322-rust-bitcoin-crate.md) — canonical Rust impl, both variants in one dep
- [BIP-0322 specification](../../raw/articles/2026-05-28-bip322-specification.md) — formats, address coverage, verification semantics
- [ldk-node signing surface (negative result)](../../raw/articles/2026-05-28-bip322-ldk-node-signing-gap.md) — the integration gap
- [OCEAN BOLT12 registration message](../../raw/articles/2026-05-28-bip322-ocean-registration-message.md) — the exact template
