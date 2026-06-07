---
title: "ldk-node signing surface: no BIP-322, no on-chain key access"
source: "https://docs.rs/ldk-node/latest/ldk_node/struct.Node.html"
type: articles
ingested: 2026-05-28
tags: [ldk-node, bip322, on-chain-wallet, signing-gap, integration]
summary: "ldk-node's Node::sign_message is the LDK node identity key, NOT a Bitcoin-address-bound signature. OnchainPayment exposes only new_address/send_to_address — no BDK wallet handle, no private-key access. Two integration paths: upstream PR or side-channel signing seed."
credibility: high
secondary_source: "https://docs.rs/ldk-node/latest/ldk_node/payment/struct.OnchainPayment.html"
---

# ldk-node signing surface — the BIP-322 gap

Path: **bip322**. The load-bearing integration finding: ldk-node does NOT expose what BIP-322 signing for OCEAN needs.

## Key findings

- **`Node::sign_message(&self, msg: &[u8]) -> String`** exists, **BUT** it signs with the LDK node identity key in LDK's own format — **not BIP-322** and **not bound to a Bitcoin address**. Unusable for OCEAN registration. Same caveat for `Node::verify_signature`.
- **`Node::onchain_payment() -> OnchainPayment`** exposes only three methods: `new_address() -> Result<Address, Error>`, `send_to_address(...)`, `send_all_to_address(...)`.
- ldk-node uses `bdk_wallet ^2.2.0` under the hood but **no escape hatch to the BDK wallet or its signer**.
- Returns rust-bitcoin `bitcoin::address::Address` — modern (segwit/taproot) addresses are produced.

## Two viable integration paths

1. **Upstream PR** to ldk-node: add `OnchainPayment::sign_bip322(address, message)` that delegates to the embedded BDK wallet's signer (BDK has the descriptor/keys; BIP-322 full format is essentially a PSBT over the synthetic `to_sign` tx).
2. **Side-channel signing seed**: the mint holds its own BIP-32 seed (separate from LDK's wallet), derives an on-chain address, registers that address with OCEAN, and signs with `bip322::sign_simple_encoded(addr, msg, wif)`. Simpler, shippable today. The OCEAN-registered address is then the *signing identity*, not necessarily the receive address — verify with OCEAN that an identity address ≠ payout address is acceptable.

## Relevance to e#

The mint cannot ship OCEAN BIP-322 support against current ldk-node by just plumbing a key out. Option 2 unblocks today; option 1 is the right long-term fix and a candidate upstream contribution.
