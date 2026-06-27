---
title: "Bark Melt Integration for ehash"
type: concept
tags: [bark, cashu, cdk, melt, integration, ehash, payout]
confidence: high
created: 2026-06-27
updated: 2026-06-27
sources:
  - ../raw/articles/2026-06-27-cdk-bark-cashu-ark-integration.md
  - ../raw/articles/2026-06-27-bark-rust-crates-integration.md
  - ../raw/articles/2026-06-27-ark-trust-model-mining-payouts.md
see_also:
  - "[[ark-protocol-and-vtxos]]"
  - "[[ark-lightning-interop]]"
---

# Bark Melt Integration for ehash

How ehash users can "melt from ehash into Bark" — converting their ehash ecash tokens into Ark VTXOs via a CDK payment processor backend.

## Architecture

```
[Miners] <--Sv2--> [ehash-mint] <--CDK MintPayment--> [barkd] --> [ASP (ark.second.tech)]
                                                                         |
                                                          [User's ark1... address receives VTXO]
```

The mint runs `barkd` as a thin REST client connected to an existing ASP. No Ark infrastructure operation needed.

## CDK Extension Point

CDK's `MintPayment` trait supports arbitrary backends. The `PaymentMethod::Custom(String)` variant allows registering `"ark"` as a melt method:

```
POST /v1/melt/quote/ark   — user provides ark1... address
POST /v1/melt/ark         — user submits proofs, mint sends VTXO
```

Two integration paths:
1. **External gRPC payment processor** (preferred by CDK maintainers)
2. **In-tree crate** implementing MintPayment directly

## Existing Implementation: cdk-bark-payment-processor

By thesimplekid (CDK core maintainer): https://github.com/thesimplekid/cdk-bark-payment-procssor

- Implements CDK's CdkPaymentProcessor gRPC service
- Wraps bark-wallet
- Routes to **arkoor** (0% fee, instant) when recipient is on same ASP
- Falls back to Ark→Lightning gateway (~20 sat flat fee) for BOLT11 destinations
- Tested on mainnet with ark.second.tech

## Melt Flow

1. **Quote**: User calls `POST /v1/melt/quote/ark` with `ark1...` address → mint returns quote with fee_reserve
2. **Execute**: User calls `POST /v1/melt/ark` with quote ID + ecash proofs → mint marks proofs PENDING
3. **Settlement**: Mint's barkd calls `POST /api/v1/wallet/send` with user's address + amount
   - Arkoor: instant (trust-based finality until next round)
   - In-round: ~1-2hr (trustless finality)
4. **Confirm**: Quote → PAID, proofs permanently burned

## barkd API for the Mint

```bash
# Send to user's Ark address (instant, 0% fee on same ASP)
POST /api/v1/wallet/send {"destination": "ark1...", "amount_sat": N}

# Check balance
GET /api/v1/wallet/balance

# Refresh VTXOs before expiry (within 2 days = free on Second's ASP)
POST /api/v1/wallet/refresh/all

# Fund the Ark wallet (board on-chain BTC)
POST /api/v1/boards/board-all
```

## Rust Crates

| Crate | Version | Role |
|-------|---------|------|
| bark-wallet | 0.2.5 | Core wallet library (20k LOC) |
| bark-rest-client | 0.2.5 | REST client for barkd |
| bark-cli | 0.2.5 | CLI binaries |

Key deps: rust-bitcoin 0.32.7, bdk_wallet 3.0.0, secp256k1 0.32.0-beta.2, tonic 0.14.2

## Atomicity Challenge

Lightning uses preimage as both settlement proof AND atomicity guarantee. Ark has no equivalent single artifact. Mitigations:
- **Saga pattern with rollback** (CDK's approach) — if send fails, proofs unmarked
- **Async by default** (like NUT-30 onchain) — quote state machine handles latency
- **NUT-14 + VHTLC** atomic swap possible but hash function mismatch (SHA-256 vs HASH160)

## Operational Requirements

1. **VTXO refresh**: barkd must refresh within 30 days (free if within 2 days of expiry)
2. **Monitoring**: alert if refresh fails or balance drops unexpectedly
3. **Backup**: mnemonic + SQLite database (mnemonic alone insufficient)
4. **Same-ASP constraint**: both mint and user must use same ASP for 0% fee arkoor transfers
5. **Lightning fallback**: always support BOLT11 melt for users not on Ark

## Fees (Second.tech ASP)

| Operation | Fee |
|-----------|-----|
| Ark-to-Ark send (same ASP) | 0% |
| Ark→Lightning send | 0.2-0.5% (min 20 sats) |
| VTXO refresh (within 2d of expiry) | 0% |

## Why This Fits ehash

1. **No per-miner inbound liquidity** — zero onboarding cost
2. **100% reliability** — same-ASP transfers always succeed (vs ~85-95% LN routing)
3. **Offline receive** — miners don't need online wallets
4. **Sub-dust preservation** — small mining shares preserved (LN trims HTLCs below ~294 sats)
5. **Proof of Reserves** — VTXO self-spend attestation proves mint solvency
6. **Mint absorbs liveness** — mint refreshes VTXOs; miners hold ecash with no expiry

## Timing Recommendation

- **Now**: Keep Lightning primary (Bark mainnet only 18 days, two critical vulns found+fixed)
- **6-12 months**: Integrate via cdk-bark-payment-processor as secondary rail
- **Hybrid**: Both rails — LN for existing users, Ark for new miners (zero onboarding)

## Related Work

- **Minerva Mint** (Z0rlord/minervamnt): Ark-backed Cashu with PoR invariant
- **Hashpool** (vnprc): mining shares as ecash (Optech #346)
- **Delving Bitcoin**: Erik De Smedt (Second CTO) proposes Ark for mining consolidation

## See Also

- [[ark-protocol-and-vtxos]] — protocol fundamentals
- [[ark-lightning-interop]] — how Ark bridges to Lightning
