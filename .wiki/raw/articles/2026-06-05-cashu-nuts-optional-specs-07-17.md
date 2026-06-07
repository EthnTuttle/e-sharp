---
title: "Cashu NUT Specifications: Optional NUTs 07-17 (Advanced Features)"
source: https://github.com/cashubtc/nuts
type: article
tags: [cashu, NUT, specification, ecash, optional, P2PK, HTLC, DLEQ, WebSocket]
created: 2026-06-05
summary: "Specification requirements for optional NUTs 07-17: token state (07), fee return (08), restore (09), spending conditions (10), P2PK (11), DLEQ (12), deterministic secrets (13), HTLCs (14), MPP (15), animated QR (16), WebSocket subscriptions (17)."
confidence: high
---

# Cashu NUT Specifications: Optional NUTs 07-17

Source: Official cashubtc/nuts GitHub repository (main branch, fetched 2026-06-05)

## NUT-07: Token State Check (Optional)

- `POST /v1/checkstate` accepts array of `Y = hash_to_curve(secret)` values
- Three proof states: `UNSPENT`, `PENDING`, `SPENT`
- Mints MUST remember which proofs are `PENDING` via mutex lock on `Proof.Y`
- Response returns states in same order as requested `Ys`; includes optional `witness` field for spent proofs with spending conditions
- Advertised via NUT-06: `{"7": {"supported": true}}`

## NUT-08: Lightning Fee Return (Optional, depends on NUT-05)

- Wallet provides blank `BlindedMessage`s alongside melt request
- Number of blank outputs = `max(ceil(log2(fee_reserve)), 1)` (0 if fee_reserve is 0)
- Mint returns `change` field with `BlindSignature`s ONLY IF wallet provided `outputs` AND inputs exceeded `total_amount_paid + fees`
- Mint decomposes overpaid fees into power-of-2 amounts, signs blank outputs, returns in order
- The `amount` field in wallet-provided blank outputs is ignored by the mint
- Advertised: `{"8": {"supported": true}}`

## NUT-09: Signature Restore (Optional)

- Mints MUST store every `BlindedMessage` and corresponding `BlindSignature` in their database every time they issue a signature
- `POST /v1/restore` accepts `outputs` (array of `BlindedMessage`s)
- Responds with matching `outputs` and `signatures` arrays of equal length
- Only responds with a `BlindSignature` if the mint has previously signed that exact `BlindedMessage`
- Significant storage requirement — all blind messages ever signed must persist
- Advertised: `{"9": {"supported": true}}`

## NUT-10: Spending Conditions (Optional, foundation for NUT-11/14)

- Well-known JSON format for `Proof.secret`: `[kind, {"nonce": str, "data": str, "tags": [[key, val1, ...], ...]}]`
- Mint MUST parse each proof's `secret`; if it deserializes into this format, execute spending conditions
- Tags are arrays of non-empty strings; first element is key, rest are values
- CRITICAL: If mint does NOT support a specific `kind`, proofs may be treated as anyone-can-spend
- Spending conditions are per-proof (not per-transaction)
- Advertised: `{"10": {"supported": true}}`

## NUT-11: Pay-to-Public-Key (Optional, depends on NUT-10, NUT-08)

- Mint MUST verify Schnorr signatures (libsecp256k1, 64-byte, on SHA256 hash of **unescaped** secret string) in `Proof.witness.signatures`
- Two signature flags:
  - `SIG_INPUTS` (default): signature per proof on its `secret`
  - `SIG_ALL`: single signature in first input covering all inputs+outputs; message = concatenation of `secret || C || amount || B_` for all, plus `quote_id` for melt
- For `SIG_ALL`: all inputs MUST have same `Secret.data` and `Secret.tags`
- Locktime: no tag = permanent lock; unexpired = active lock; expired = refund keys can spend (or anyone if no refund tag)
- Multisig: `n_sigs` tag sets threshold; counts unique pubkeys with valid sigs (not number of sigs, due to non-deterministic Schnorr)
- Advertised: `{"11": {"supported": true}}`

## NUT-12: DLEQ Proofs (Optional)

- Mint MUST produce DLEQ proofs `(e, s)` in `BlindSignature` responses for mint and swap operations when enabled
- Proves mint used same private key `a` for public key `A = a*G` and blind signature `C' = a*B'`
- Hash function: SHA256 of concatenated **uncompressed** (65-byte) hex representations of R1, R2, A, C'
- Wallets MUST verify DLEQ proof if included in BlindSignature response
- For user-to-user transfer: proof includes blinding factor `r` so receiver can verify independently
- PRIVACY: blinding factor `r` must NEVER be shared with the mint
- Test vectors: `tests/12-tests.md`
- Advertised: `{"12": {"supported": true}}`

## NUT-13: Deterministic Secrets (Wallet-side, mint supports via NUT-09)

- Wallets derive `secret` and blinding factor `r` deterministically from BIP39 seed + keyset ID + counter
- V01 keysets: HMAC-SHA256 derivation `HMAC_SHA256(seed, "Cashu_KDF_HMAC_SHA256" || keyset_id || counter || type_byte)` with result reduced mod secp256k1 order for `r`
- V00 keysets (deprecated): BIP32 derivation path `m/129372'/0'/keyset_k_int'/counter_k'/[0|1]`
- Restore uses NUT-09: generates batches of 100 BlindedMessages, terminates after 3 consecutive empty batches
- Counter management per-keyset; wallets MUST check spent state (NUT-07) after restoration
- Mint requirement: implement NUT-09 restore endpoint; for v01 keysets, must try BOTH HMAC-SHA256 and BIP32 derivations

## NUT-14: Hashed Timelock Contracts (Optional, depends on NUT-11)

- Extends P2PK by placing SHA-256 hash in `Secret.data`; spending requires preimage in `Proof.witness.preimage`
- Mint verification: `SHA256(hex_to_bytes(witness.preimage)) == hex_to_bytes(secret.data)`
- Two spending paths: receiver (preimage + signature, always available) and sender/refund (signature only, post-locktime)
- If `refund` tag absent → anyone-can-spend post-locktime; if `locktime` absent → permanently locked to hash path only
- Security: if mint doesn't support NUT-14, proofs treated as anyone-can-spend

## NUT-15: Multi-Path Payments (Optional)

- Split Lightning invoice across multiple mints: `amount_total = amount_1 + amount_2 + ...`
- Wallet sends `POST /v1/melt/quote/bolt11` with `options.mpp.amount` specifying partial amount in millisats
- Atomicity guarantee: "Either all payments will be successful or all of them will fail"
- Mints MUST support BOLT-4 compatible multi-path payments
- Advertised via NUT-06

## NUT-16: Animated QR Codes (Wallet-side only)

- Uses UR (Uniform Resource) protocol from Blockchain Commons for multi-frame QR encoding
- No mint-side requirements — purely wallet UX concern

## NUT-17: WebSocket Subscriptions (Optional)

- WebSocket endpoint at `/v1/ws` using JSON-RPC 2.0 format
- Methods: subscribe/unsubscribe
- Subscription kinds: `bolt11_mint_quote`, `bolt11_melt_quote`, `bolt12_mint_quote`, `bolt12_melt_quote`, `proof_state`
- MUST: upon accepting subscription, mint MUST first send current state, then continue with updates
- Filters are arrays of quote IDs or proof Y-values; `subId` is wallet-generated UUID
- Advertised via NUT-06 per method-unit pair
