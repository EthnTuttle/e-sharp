---
title: "Cashu NUT Specifications: Recent/Experimental NUTs 18-30"
source: https://github.com/cashubtc/nuts
type: article
tags: [cashu, NUT, specification, ecash, payment-request, auth, BOLT12, onchain, batch]
created: 2026-06-05
summary: "Specification requirements for NUTs 18-30: payment requests (18), cached responses (19), signature on quote (20), authentication (21/22), BOLT11 (23), HTTP 402 (24), BOLT12 (25), bech32m requests (26), Nostr backup (27), P2BK (28), batch mint (29), onchain (30)."
confidence: high
---

# Cashu NUT Specifications: Recent/Experimental NUTs 18-30

Source: Official cashubtc/nuts GitHub repository (main branch, fetched 2026-06-05)

## NUT-18: Payment Requests (Wallet-side)

- `creqA` prefix + CBOR + base64url encoding
- Fields: `i` (id), `a` (amount), `u` (unit), `s` (single-use), `m` (mint URLs), `d` (description), `t` (transports), `nut10` (locking conditions)
- Transport types: `nostr` (NIP-17 DM) and `post` (HTTP POST)
- Payload includes proofs with DLEQ
- Mint requirement: none directly — wallet-to-wallet protocol, but mints must support underlying token format and DLEQ

## NUT-19: Cached Responses (Optional, mint-side)

- Protects against fund loss during network interruptions on mint/swap/melt operations
- Mint creates cache key from method + path + request payload; stores successful (200) responses
- TTL can be integer (seconds) or null (indefinite)
- Advertise in NUT-06: `"19": {"ttl": <int|null>, "cached_endpoints": [{"method": "POST", "path": "/v1/mint/bolt11"}, ...]}`
- Implementation: use fast insertion/lookup/eviction (Redis or in-memory)
- Critical for production mints to prevent double-spending or fund loss on retried requests

## NUT-20: Signature on Mint Quote (Optional)

- Wallet provides `pubkey` (compressed secp256k1, 33 bytes hex) when requesting mint quote
- Minting requires BIP340 Schnorr signature over `SHA256(quote || B_0 || ... || B_(n-1))` where B_n are hex-encoded blinded messages
- Mint MUST reject mint requests without valid signature when quote has pubkey
- Error codes: 20008 (quote has pubkey but no/invalid signature), 20009 (quote requires pubkey but none given)
- Advertise: `"20": {"supported": true}`
- Privacy: wallets SHOULD use unique pubkey per quote

## NUT-21: Clear Authentication (Optional)

- OAuth 2.0 / OIDC-based user authentication for mint access control
- Mint declares protected endpoints in NUT-06 info
- Wallets send CAT JWT in `Clear-auth` header
- Error codes: 30001 (requires clear auth), 30002 (auth failed)
- Requires OIDC provider configuration

## NUT-22: Blind Authentication (Optional, depends on NUT-21)

- BATs (Blind Authentication Tokens) function as ecash with unit `auth`, denomination `1`
- Single-use per request; wallets send in `Blind-auth` header
- Depends on NUT-21 for initial identity verification
- Mint must return DLEQ proofs; advertise `bat_max_mint` and protected endpoints
- Error codes: 31001-31004

## NUT-23: BOLT11 Payment Method

- Formalizes BOLT11 as a payment method for NUT-04/NUT-05
- Standard mint/melt quote flow with states UNPAID/PAID/ISSUED
- Mints declare `description` support and min/max amounts
- This is what most mints use today for Lightning integration

## NUT-24: HTTP 402 Payment Required (Wallet-side)

- Server returns 402 with `X-Cashu` header containing NUT-18 payment request
- Client retries with `cashuB` token in `X-Cashu` header
- Mint requirement: none beyond standard token verification

## NUT-25: BOLT12 Payment Method

- Like BOLT11 but offers can be paid multiple times (multiple issuances per quote)
- Requires NUT-20 pubkey for all mint quotes
- Tracks `amount_paid` vs `amount_issued` for partial minting

## NUT-26: Bech32m Payment Request Encoding (Wallet-side)

- Alternative to NUT-18's CBOR+base64 using Bech32m with TLV
- `creqb1` prefix; 30-60% size reduction
- No additional mint requirements

## NUT-27: Nostr Mint Backup (Wallet-side)

- Wallet backs up mint list to Nostr relays using NIP-78 + NIP-44 v2 encryption
- No mint implementation requirements

## NUT-28: Pay-to-Blinded-Key / P2BK (Optional)

- IMPORTANT: The official NUT-28 is P2BK — a privacy extension to NUT-11's P2PK
- Uses ECDH shared secret + SHA-256 derivation to blind receiver public keys
- Proof object gains `p2pk_e` field (ephemeral pubkey, 33-byte compressed)
- Mint sees standard P2PK data and performs NO special validation — blinding is transparent to the mint
- NOTE: ehash-mint's "NUT-28" (quote lookup by pubkey) is a CUSTOM EXTENSION unrelated to official NUT-28

## NUT-29: Batched Mint (Optional)

- Atomic batch minting of multiple quotes in one request
- Endpoint: `POST /v1/mint/{method}/batch`
- Strict validation: all quotes must be unique, same method/unit, all PAID
- Integrates with NUT-20 signatures
- Advertise `max_batch_size` in NUT-06

## NUT-30: Onchain Payment Method

- Mint/melt via Bitcoin onchain transactions
- Requires NUT-20 pubkey for all mint quotes (mandatory, not optional)
- Supports multiple deposits to one address; tracks `amount_paid`/`amount_issued`
- Fee options with `estimated_blocks`; melt is always asynchronous (returns PENDING)
- Not yet implemented in any production mint

## Mint-Relevant vs Wallet-Only Classification

**Mint must implement (if advertised)**:
- NUT-19 (Cached Responses)
- NUT-20 (Signature on Mint Quote)
- NUT-21 (Clear Auth)
- NUT-22 (Blind Auth)
- NUT-23 (BOLT11 method)
- NUT-25 (BOLT12 method)
- NUT-29 (Batch Mint)
- NUT-30 (Onchain method)

**Wallet-only (no mint implementation)**:
- NUT-18 (Payment Requests)
- NUT-24 (HTTP 402)
- NUT-26 (Bech32m encoding)
- NUT-27 (Nostr Backup)
- NUT-28 (P2BK — transparent to mint)
