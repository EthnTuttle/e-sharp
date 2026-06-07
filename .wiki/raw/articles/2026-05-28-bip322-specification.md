---
title: "BIP-0322 — Generic Signed Message Format (specification)"
source: "https://github.com/bitcoin/bips/blob/master/bip-0322.mediawiki"
type: articles
ingested: 2026-05-28
tags: [bip322, bip137, bitcoin, signing, spec]
summary: "The BIP-322 specification: three live formats (Simple, Full, Proof of Funds) plus Legacy BIP-137. Verifier reconstructs the virtual to_spend from the message and runs consensus script execution."
credibility: high
---

# BIP-0322 — Generic Signed Message Format

Path: **bip322**. The spec.

## Key findings

- **Three live formats** with HRP prefixes: **Simple (`smp`)**, **Full (`ful`)**, **Proof of Funds (`pof`)**; plus Legacy ECDSA (BIP-137 compatible, P2PKH only — discouraged for new code).
- **Simple** = base64 of consensus-encoded witness stack. **Full** = base64 of the entire `to_sign` transaction. Both work for P2WPKH / P2WSH / P2TR.
- **Verifier inputs** are exactly the three things OCEAN's UI collects: `(address, message, signature_string)`. No chain access needed for simple/full (only PoF needs UTXO state).
- Verification reconstructs the virtual `to_spend` from the message, decodes the signature into `to_sign`, then runs consensus script execution with SIGHASH_ALL / LOW_S / CLEANSTACK flags.
- **Address coverage**: P2PKH (legacy only), P2WPKH (all formats), P2WSH (simple/full/pof), P2TR (simple/full/pof), P2SH-P2WPKH (legacy only — discouraged).

## Relevance to e#

Ground truth for the wire format. Confirms BIP-322 simple base64 (Electrum-compatible) is the right choice for OCEAN, since OCEAN docs explicitly reference Electrum-produced signatures.
