---
title: "Cashu NUT Compliance Checklist for Ecash Mints"
category: concept
sources:
  - raw/articles/2026-06-05-cashu-nuts-mandatory-specs-00-06.md
  - raw/articles/2026-06-05-cashu-nuts-optional-specs-07-17.md
  - raw/articles/2026-06-05-cashu-nuts-optional-specs-18-30.md
  - raw/articles/2026-06-05-cashu-cdk-nut-compliance-matrix.md
  - raw/articles/2026-06-05-cashu-nut-compliance-pitfalls.md
  - raw/articles/2026-06-05-cashu-nut-testing-conformance.md
created: 2026-06-05
updated: 2026-06-05
tags: [cashu, NUT, compliance, ecash, mint, specification, checklist]
aliases: [NUT compliance, Cashu spec checklist, mint compliance]
confidence: high
volatility: warm
verified: 2026-06-05
summary: "Complete compliance checklist for Cashu ecash mints covering all 31 NUTs (00-30). Classifies mandatory vs optional, maps CDK automatic handling, identifies critical implementation pitfalls, and provides testing validation paths."
---

# Cashu NUT Compliance Checklist for Ecash Mints

> The Cashu protocol is defined by 31 NUT (Notation, Utilization, and Terminology) specifications. NUTs 00-06 are **mandatory** — all wallets and mints MUST implement them. NUTs 07-30 are **optional** — mints CAN implement them and MUST advertise support via the NUT-06 info endpoint. This article provides a complete compliance checklist for mint operators, with emphasis on what CDK handles automatically vs what requires operator attention.

## Mandatory NUTs (00-06): Full Compliance Required

### NUT-00: Cryptographic Primitives & Token Format

- [ ] Implement BDHKE: `hash_to_curve` with domain separator `b"Secp256k1_HashToCurve_Cashu_"`
- [ ] Support three data models: `BlindedMessage`, `BlindSignature`, `Proof`
- [ ] Verify proofs: `k * hash_to_curve(secret) == C`
- [ ] Track spent secrets for double-spend prevention
- [ ] Return errors as HTTP 400 with `{"detail": str, "code": int}`
- [ ] Parse V4 tokens (`cashuB` prefix, CBOR); V3 (`cashuA`) deprecated but parseable

**CDK status**: Fully automatic via signatory layer.

### NUT-01: Mint Public Key Exchange

- [ ] `GET /v1/keys` → return only active keysets with compressed secp256k1 pubkeys
- [ ] Keys as `{amount: pubkey}` map per denomination
- [ ] Response includes `id`, `unit`, `active`, `input_fee_ppk`, `final_expiry`
- [ ] Amounts in Minor Unit of currency

**CDK status**: Fully automatic.

### NUT-02: Keysets and Fees

- [ ] Maintain at least one `active` keyset at all times
- [ ] Inactive keysets: accept inputs, MUST NOT sign outputs
- [ ] Keyset ID V2 derivation: sort by amount, concatenate, append metadata (only non-zero fee/non-null expiry), SHA-256, prefix `01`
- [ ] Fee formula: `(sum(input_fee_ppk) + 999) // 1000` — integer division only
- [ ] Enforce conservation: `sum(inputs) - fees == sum(outputs)`
- [ ] `GET /v1/keysets` → list all keysets with metadata
- [ ] `GET /v1/keys/{keyset_id}` → keys for any specific keyset

**CDK status**: Fully automatic. **PITFALL**: Conditional field inclusion in V2 ID derivation — zero/null values MUST be excluded.

### NUT-03: Swap

- [ ] `POST /v1/swap` → accept `{inputs: [Proof], outputs: [BlindedMessage]}`
- [ ] Verify all proofs, check none spent, invalidate atomically
- [ ] Return `{signatures: [BlindSignature]}` — one per output, in order
- [ ] Enforce conservation with fees

**CDK status**: Fully automatic. **PITFALL**: BlindSignature ordering MUST match output ordering (DB queries need ORDER BY).

### NUT-04: Mint Tokens

- [ ] `POST /v1/mint/quote/{method}` → generate quote with payment request
- [ ] Quote IDs: UUIDv7, unique, secret, NOT derivable from payment request
- [ ] State machine: UNPAID → PAID → ISSUED
- [ ] `GET /v1/mint/quote/{method}/{quote_id}` → state check
- [ ] `POST /v1/mint/{method}` → verify payment, sign outputs
- [ ] Output amounts MUST sum to quoted amount

**CDK status**: Auto-configured when payment processor added.

### NUT-05: Melt Tokens

- [ ] `POST /v1/melt/quote/{method}` → quote with fee_reserve
- [ ] State machine: UNPAID → PENDING → PAID
- [ ] Wallet inputs cover `amount + fee_reserve + input_fees`
- [ ] Return `payment_preimage` on success
- [ ] Support `prefer_async: true` for immediate PENDING response
- [ ] `GET /v1/melt/quote/{method}/{quote_id}` → state polling

**CDK status**: Auto-configured when payment processor added. **PITFALL**: Proof state rollback on melt failure — pending proofs MUST revert to unspent.

### NUT-06: Mint Information

- [ ] `GET /v1/info` → return capabilities and metadata
- [ ] `nuts` object: per-NUT settings (04/05 methods, optional NUT supported flags)
- [ ] Display `motd` requirement: wallets MUST display message of the day
- [ ] Optional: name, pubkey, version, description, contact, icon_url, urls, time, tos_url

**CDK status**: Built from MintBuilder settings automatically.

## Optional NUTs: CDK Auto-Enabled (07-12, 14, 20, 29)

These are enabled by default in `MintBuilder::new()`:

### NUT-07: Token State Check

- [ ] `POST /v1/checkstate` → accept Y-values, return states
- [ ] Track: UNSPENT, PENDING, SPENT
- [ ] Mutex lock on PENDING proofs
- [ ] Return witness data for spent proofs with spending conditions
- [ ] Advertise: `{"7": {"supported": true}}`

### NUT-08: Lightning Fee Return

- [ ] Accept blank BlindedMessages in melt request
- [ ] Decompose overpaid fees into power-of-2 amounts
- [ ] Sign and return in same positional order
- [ ] Only return if wallet provided outputs AND overpaid
- [ ] Advertise: `{"8": {"supported": true}}`

### NUT-09: Signature Restore

- [ ] Store ALL BlindedMessage/BlindSignature pairs permanently
- [ ] `POST /v1/restore` → return matching signatures for known messages
- [ ] Significant storage requirement
- [ ] Advertise: `{"9": {"supported": true}}`

### NUT-10: Spending Conditions

- [ ] Parse well-known secret format: `[kind, {nonce, data, tags}]`
- [ ] Enforce conditions per-proof
- [ ] Reject or handle unknown kinds (DO NOT treat as anyone-can-spend if advertised)
- [ ] Advertise: `{"10": {"supported": true}}`

### NUT-11: P2PK (Pay-to-Public-Key)

- [ ] Verify 64-byte Schnorr signatures on SHA256(unescaped secret string)
- [ ] Implement SIG_INPUTS (per-proof) and SIG_ALL (aggregated message)
- [ ] SIG_ALL message: `secret || C || amount || B_` for all inputs/outputs (+ quote_id for melt)
- [ ] Locktime: check expiry, enable refund path post-expiry
- [ ] Multisig: count unique pubkeys with valid sigs
- [ ] Advertise: `{"11": {"supported": true}}`

**PITFALL**: Hex normalization — signature dedup must use lowercase comparison.

### NUT-12: DLEQ Proofs

- [ ] Generate `(e, s)` proofs in every BlindSignature (mint + swap)
- [ ] Hash: SHA256 of uncompressed (65-byte) hex of R1, R2, A, C'
- [ ] Include in BlindSignature responses
- [ ] Advertise: `{"12": {"supported": true}}`

### NUT-14: HTLCs

- [ ] Verify: `SHA256(hex_to_bytes(witness.preimage)) == hex_to_bytes(secret.data)`
- [ ] Receiver path: preimage + signature (always available)
- [ ] Sender/refund path: signature only (post-locktime)
- [ ] Advertise: `{"14": {"supported": true}}`

### NUT-20: Signature on Mint Quote

- [ ] Accept `pubkey` in mint quote request
- [ ] Verify BIP340 Schnorr signature over `SHA256(quote || B_0 || ... || B_(n-1))`
- [ ] Reject unsigned requests when quote has pubkey
- [ ] Error codes: 20008, 20009
- [ ] Advertise: `{"20": {"supported": true}}`

### NUT-29: Batched Mint

- [ ] `POST /v1/mint/{method}/batch` → atomic batch minting
- [ ] Validate: all quotes unique, same method/unit, all PAID
- [ ] Integrate with NUT-20 signatures
- [ ] Advertise `max_batch_size` in NUT-06

## Optional NUTs: Auto-Configured from Backend (15, 17, 19, 23, 25)

### NUT-15: Multi-Path Payments

- [ ] Support `options.mpp.amount` in melt quote
- [ ] Atomicity: all partial payments succeed or all fail
- [ ] Enabled if Lightning backend reports MPP support

### NUT-17: WebSocket Subscriptions

- [ ] `/v1/ws` endpoint, JSON-RPC 2.0
- [ ] Kinds: bolt11_mint_quote, bolt11_melt_quote, bolt12_mint_quote, bolt12_melt_quote, proof_state
- [ ] On subscribe: send current state immediately, then updates
- [ ] Auto-added per payment method

### NUT-19: Cached Responses

- [ ] Cache successful (200) responses keyed by method + path + payload
- [ ] Configurable TTL
- [ ] Advertise cached endpoints in NUT-06
- [ ] Prevents fund loss on retried requests (idempotency layer)

### NUT-23: BOLT11 Method

- [ ] Standard mint/melt quote flow with BOLT11 invoices
- [ ] Declare `description` support and min/max amounts

### NUT-25: BOLT12 Method

- [ ] Offers can be paid multiple times
- [ ] Requires NUT-20 pubkey for all mint quotes
- [ ] Track `amount_paid` vs `amount_issued`

## Optional NUTs: Explicit Configuration (21, 22)

### NUT-21: Clear Authentication

- [ ] OIDC provider configured
- [ ] Declare protected endpoints in NUT-06
- [ ] Validate CAT JWT in `Clear-auth` header

### NUT-22: Blind Authentication

- [ ] Depends on NUT-21
- [ ] BATs with unit `auth`, single-use per request
- [ ] Validate in `Blind-auth` header

## Wallet-Only NUTs (No Mint Implementation)

- NUT-13: Deterministic secrets (mint supports via NUT-09)
- NUT-16: Animated QR codes
- NUT-18: Payment requests
- NUT-24: HTTP 402
- NUT-26: Bech32m payment requests
- NUT-27: Nostr mint backup
- NUT-28: P2BK (transparent to mint — standard P2PK verification)

## Not Yet Implemented

- NUT-30: Onchain method (requires NUT-20; melt always async)

## Critical Implementation Pitfalls

1. **BlindSignature ordering**: DB queries MUST preserve positional correspondence with request
2. **Secret serialization non-canonical**: Never deserialize+reserialize — treat as opaque string for signatures
3. **Keyset ID V2 conditional fields**: Zero/null values excluded from hash preimage
4. **Proof state rollback**: Melt failure MUST revert pending → unspent atomically
5. **NUT-13 dual derivation**: Restore for v01 keysets must try BOTH HMAC-SHA256 and BIP32
6. **Hex normalization**: All comparisons lowercase (signature dedup bypass otherwise)
7. **Fee accounting per-unit-per-keyset**: Don't cross-contaminate unit fee counters

## ehash-mint Specific Notes

- ehash-mint's "NUT-28" (quote lookup by pubkey) is a **custom extension** — official NUT-28 is P2BK (unrelated)
- The custom ehash payment method uses `PaymentMethod::Custom("ehash")` and gets full NUT-04/05/17/19/29 routing automatically
- NUT-19 cached responses are particularly important for mining share delivery reliability
- NUT-20 aligns with ehash-mint's pubkey-on-quote pattern but uses different signing scheme

## Validation Path

1. **Unit tests**: Official test vectors exist for NUTs 00, 01, 02, 11, 12, 13, 18, 20, 26, 27, 28, 29
2. **Integration tests**: CDK test infrastructure (Tokio + SQLite + fake Lightning)
3. **Cross-wallet**: Docker Nutshell ↔ CDK mint interop (CI workflow: `just test-nutshell`)
4. **No standalone conformance tool** exists — testing is per-implementation

## See Also

- [[bitcoin-lightning-mint-operations|Bitcoin / Lightning / Mint Operations]] ([Bitcoin / Lightning / Mint Operations](../concepts/bitcoin-lightning-mint-operations.md)) — operating the CDK mint in production
- [[mint-liquidity-threshold-tuning|Mint Liquidity Threshold Tuning]] ([Mint Liquidity Threshold Tuning](../concepts/mint-liquidity-threshold-tuning.md)) — rotation cadence and fee economics
- [[cashu-nut-specification-reference|Cashu NUT Specification Reference]] ([Cashu NUT Specification Reference](../references/cashu-nut-specification-reference.md)) — full NUT registry with status and API surface

## Sources

- [Mandatory NUT Specs 00-06](../../raw/articles/2026-06-05-cashu-nuts-mandatory-specs-00-06.md)
- [Optional NUT Specs 07-17](../../raw/articles/2026-06-05-cashu-nuts-optional-specs-07-17.md)
- [Recent NUT Specs 18-30](../../raw/articles/2026-06-05-cashu-nuts-optional-specs-18-30.md)
- [CDK NUT Compliance Matrix](../../raw/articles/2026-06-05-cashu-cdk-nut-compliance-matrix.md)
- [NUT Compliance Pitfalls](../../raw/articles/2026-06-05-cashu-nut-compliance-pitfalls.md)
- [NUT Conformance Testing](../../raw/articles/2026-06-05-cashu-nut-testing-conformance.md)
