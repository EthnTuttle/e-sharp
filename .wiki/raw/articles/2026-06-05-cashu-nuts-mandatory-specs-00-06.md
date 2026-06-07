---
title: "Cashu NUT Specifications: Mandatory Protocol (NUT-00 through NUT-06)"
source: https://github.com/cashubtc/nuts
type: article
tags: [cashu, NUT, specification, ecash, protocol, mandatory, compliance]
created: 2026-06-05
summary: "Complete specification requirements for the 7 mandatory Cashu NUTs that all mints MUST implement: cryptographic primitives (NUT-00), key exchange (NUT-01), keysets/fees (NUT-02), swap (NUT-03), minting (NUT-04), melting (NUT-05), and mint info (NUT-06)."
confidence: high
---

# Cashu NUT Specifications: Mandatory Protocol (NUT-00 through NUT-06)

Source: Official cashubtc/nuts GitHub repository (main branch, fetched 2026-06-05)

## NUT-00: Notation, Utilization, and Terminology

Defines the Blind Diffie-Hellman Key Exchange (BDHKE) protocol foundation:

- `hash_to_curve` uses domain separator `b"Secp256k1_HashToCurve_Cashu_"`, secp256k1 curve, SHA-256 hashing with counter for point derivation
- Three core data models a mint MUST implement:
  - `BlindedMessage`: inputs from wallet (amount, keyset id, blinded point B_)
  - `BlindSignature`: mint response (amount, keyset id, signed point C_)
  - `Proof`: spendable token (amount, id, secret, unblinded signature C)
- Error format: HTTP 400 with `{"detail": str, "code": int}`
- V4 token format (CBOR-based, `cashuB` prefix) is current standard; V3 (`cashuA` prefix, base64 JSON) is deprecated
- Verification formula: mint checks `k * hash_to_curve(secret) == C` and tracks spent secrets for double-spend prevention

## NUT-01: Mint Public Key Exchange

- `GET /v1/keys` returns only `active` keysets (keysets the mint will sign new outputs with)
- Compressed Secp256k1 public key format required
- Keys are maps of `{amount: pubkey}` for each denomination
- Supported units: `sat`, `msat`, `btc`, `auth` (NUT-22), ISO 4217 codes
- Amounts represent the Minor Unit of the currency
- Response: `{"keysets": [{"id": hex_str, "unit": str, "active": bool, "input_fee_ppk": int|null, "final_expiry": unix_timestamp|null, "keys": {amount: pubkey}}]}`

## NUT-02: Keysets and Fees

- Mint MUST have at least one `active` keyset at all times
- Inactive keysets accept inputs but MUST NOT sign new outputs
- Keyset ID V2 derivation (prefix `01`): sort keys by amount ascending, concatenate as `"amount:pubkey_hex"` comma-separated, append `"|unit:sat"`, optionally `"|input_fee_ppk:100"` (only if non-zero), optionally `"|final_expiry:..."`, SHA-256 hash, prefix with `"01"`
- Fee formula: `fees = (sum(input_fee_ppk for each input) + 999) // 1000` — integer division, never floating point
- Conservation equation: `sum(inputs) - fees == sum(outputs)`
- `GET /v1/keysets` lists all keysets (active and inactive) with id, unit, active status, input_fee_ppk, final_expiry
- `GET /v1/keys/{keyset_id}` fetches keys of any specific keyset
- `final_expiry`: after this unix timestamp, mint is no longer obliged to honor tokens from that keyset

## NUT-03: Swap Tokens

- `POST /v1/swap` accepts `{"inputs": [Proof], "outputs": [BlindedMessage]}`
- Mint MUST verify all input Proofs (signature validity), check none already spent, then invalidate atomically
- Returns `{"signatures": [BlindSignature]}` — one blind signature per output
- Conservation: `sum(inputs) - fees == sum(outputs)`
- Most fundamental operation — used for splitting tokens AND for receiving tokens (recipient redeems sender's proofs)

## NUT-04: Mint Tokens

- Two-step process: (1) `POST /v1/mint/quote/{method}` for payment request, (2) `POST /v1/mint/{method}` with quote ID + blinded outputs after payment
- Quote ID MUST be unique, random, secret between user and mint, NOT derivable from payment request
- Quote states: `"UNPAID"` → `"PAID"` → `"ISSUED"`
- `GET /v1/mint/quote/{method}/{quote_id}` for state checking
- Mint MUST verify payment received before signing outputs; output amounts must sum to quoted amount
- NUT-06 settings advertise supported method/unit pairs with min/max amounts

## NUT-05: Melt Tokens

- Two-step: (1) `POST /v1/melt/quote/{method}` with payment request → quote (amount + fee_reserve), (2) `POST /v1/melt/{method}` with quote ID + input Proofs
- Quote states: `"UNPAID"` → `"PENDING"` → `"PAID"`
- Wallet provides inputs covering `amount + fee_reserve + input_fees`; mint returns `payment_preimage` on success
- Async support: `prefer_async: true` → mint responds immediately with `"PENDING"` state
- Optional `outputs` field enables Lightning fee change return (NUT-08)
- `GET /v1/melt/quote/{method}/{quote_id}` for polling state

## NUT-06: Mint Information

- `GET /v1/info` returns mint metadata and supported NUT capabilities
- Required `nuts` object advertises per-NUT settings: NUT-04/05 methods/units/limits, boolean `supported` flags for optional NUTs
- Optional fields: `name`, `pubkey` (hex), `version` ("Implementation/x.y.z"), `description`, `description_long`, `contact`, `motd` (wallets MUST display), `icon_url`, `urls`, `time`, `tos_url`
- NUT-04/05 structure: `{"methods": [{"method": str, "unit": str, "min_amount": int|null, "max_amount": int|null}], "disabled": bool}`

## Complete Mint API Surface (Core)

| Endpoint | NUT | Method | Purpose |
|----------|-----|--------|---------|
| `/v1/keys` | 01 | GET | Active keysets with public keys |
| `/v1/keysets` | 02 | GET | All keyset metadata |
| `/v1/keys/{keyset_id}` | 02 | GET | Keys for specific keyset |
| `/v1/swap` | 03 | POST | Swap/split tokens |
| `/v1/mint/quote/{method}` | 04 | POST | Request mint quote |
| `/v1/mint/quote/{method}/{quote_id}` | 04 | GET | Check mint quote state |
| `/v1/mint/{method}` | 04 | POST | Execute mint |
| `/v1/melt/quote/{method}` | 05 | POST | Request melt quote |
| `/v1/melt/quote/{method}/{quote_id}` | 05 | GET | Check melt quote state |
| `/v1/melt/{method}` | 05 | POST | Execute melt |
| `/v1/info` | 06 | GET | Mint information |
