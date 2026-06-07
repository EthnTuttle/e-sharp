---
title: "CDK NUT Compliance Matrix: What CDK Handles Automatically"
source: https://github.com/cashubtc/cdk
type: article
tags: [cashu, CDK, NUT, compliance, implementation, cdk-mintd, MintBuilder]
created: 2026-06-05
summary: "Systematic mapping of which NUTs CDK handles automatically (zero-config), which are auto-configured from payment backend, and which require explicit operator configuration. Based on CDK source code analysis (MintBuilder, cdk-mintd reference)."
confidence: high
---

# CDK NUT Compliance Matrix

Source: CDK source code analysis (MintBuilder::new() in builder.rs, cdk-mintd/src/lib.rs), fetched 2026-06-05

## Fully Automatic (zero config needed)

These NUTs are enabled by default in `MintBuilder::new()`:

| NUT | Feature | How CDK Handles It |
|-----|---------|-------------------|
| 00 | Cryptography/Models | Built into signatory layer |
| 01 | Public key exchange | Keyset management in signatory |
| 02 | Keysets and fees | Keyset lifecycle + fee calculation |
| 03 | Swap | Core swap handler with fee enforcement |
| 06 | Mint info | Built from builder settings automatically |
| 07 | Token state check | Enabled by default; proof state tracking |
| 08 | Fee return | Enabled by default; overpaid fee decomposition |
| 09 | Signature restore | Enabled by default; stores all BlindedMessage/BlindSignature pairs |
| 10 | Spending conditions | Parsing + enforcement in verify_spending_conditions() |
| 11 | P2PK | Schnorr verification, locktime, multisig |
| 12 | DLEQ proofs | Generated inside blind_sign() automatically |
| 14 | HTLCs | Preimage verification, extends P2PK |
| 20 | Signature on mint quote | Quote authentication with pubkey |
| 29 | Batch mint | Enabled by default, max 100 items |

## Auto-configured from Payment Backend

These NUTs are enabled based on which payment processors are registered:

| NUT | Feature | Trigger |
|-----|---------|---------|
| 04 | Minting | Routes created per `add_payment_processor()` call |
| 05 | Melting | Routes created per `add_payment_processor()` call |
| 15 | MPP | Enabled if backend reports `bolt11_settings.mpp` support |
| 17 | WebSocket | Auto-added per payment method via `with_supported_websockets()` |
| 19 | Cached responses | Enabled by default for swap/mint/melt endpoints via `configure_cache()` |
| 23 | BOLT11 | If backend supports bolt11 |
| 25 | BOLT12 | If backend supports bolt12 |

## Requires Explicit Operator Configuration

| NUT | Feature | Configuration |
|-----|---------|---------------|
| 21 | Clear Auth | `with_auth()` + OIDC discovery URL + client ID |
| 22 | Blind Auth | `with_blind_auth()` + OIDC + BAT config |

## Not Implemented / Wallet-Only

| NUT | Feature | Status |
|-----|---------|--------|
| 13 | Deterministic secrets | Wallet-side; mint supports via NUT-09 |
| 16 | Animated QR | Wallet UX; CDK doesn't implement |
| 18 | Payment requests | Wallet-to-wallet protocol |
| 24 | HTTP 402 | Not implemented anywhere |
| 26 | Bech32m encoding | Wallet-side |
| 27 | Nostr backup | Wallet-side |
| 28 | P2BK | Transparent to mint (standard P2PK verification) |
| 30 | Onchain | Not yet implemented |

## CDK Architecture for NUT Compliance

The `Signatory` trait has 4 methods: `blind_sign()`, `verify_proofs()`, `keysets()`, `rotate_keyset()`.
- Can be embedded (local seed) or remote (gRPC) — both provide identical NUT compliance
- DLEQ proofs generated inside `blind_sign()` automatically
- Spending conditions verified at the `cashu` crate level via `verify_spending_conditions()` during swap/melt

Custom payment methods (like ehash-mint's hashrate method) use `PaymentMethod::Custom(String)` and get full NUT-04/05/17/19/29 route generation automatically.

## Implications for ehash-mint

ehash-mint wraps CDK, so it gets NUTs 00-12, 14, 15, 17, 19, 20, 23, 25, 29 automatically. The operator responsibilities are:
1. Provide a payment backend (the custom ehash payment processor)
2. Provide a database (SQLite or Postgres)
3. Provide a seed/signatory
4. Optionally configure authentication (NUT-21/22) for miner access control
