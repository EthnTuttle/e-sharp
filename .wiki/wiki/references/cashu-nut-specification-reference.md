---
title: "Cashu NUT Specification Reference"
category: reference
sources:
  - raw/articles/2026-06-05-cashu-nuts-mandatory-specs-00-06.md
  - raw/articles/2026-06-05-cashu-nuts-optional-specs-07-17.md
  - raw/articles/2026-06-05-cashu-nuts-optional-specs-18-30.md
  - raw/articles/2026-06-05-cashu-cdk-nut-compliance-matrix.md
created: 2026-06-05
updated: 2026-06-05
tags: [cashu, NUT, specification, reference, API, registry]
aliases: [NUT registry, Cashu spec reference, NUT API]
confidence: high
volatility: warm
verified: 2026-06-05
summary: "Complete registry of all 31 Cashu NUT specifications with status, API endpoints, CDK support level, and implementation status across the ecosystem."
---

# Cashu NUT Specification Reference

> Quick-reference for the full NUT registry. For compliance details, see [[cashu-nut-compliance-checklist|Cashu NUT Compliance Checklist]].

## Full NUT Registry

| NUT | Name | Status | Mint Endpoint(s) | CDK Support |
|-----|------|--------|-------------------|-------------|
| 00 | Cryptography & Models | **Mandatory** | — (foundation) | Auto |
| 01 | Mint Public Keys | **Mandatory** | `GET /v1/keys` | Auto |
| 02 | Keysets & Fees | **Mandatory** | `GET /v1/keysets`, `GET /v1/keys/{id}` | Auto |
| 03 | Swap | **Mandatory** | `POST /v1/swap` | Auto |
| 04 | Mint Tokens | **Mandatory** | `POST /v1/mint/quote/{m}`, `GET .../quote/{m}/{id}`, `POST /v1/mint/{m}` | Backend-configured |
| 05 | Melt Tokens | **Mandatory** | `POST /v1/melt/quote/{m}`, `GET .../quote/{m}/{id}`, `POST /v1/melt/{m}` | Backend-configured |
| 06 | Mint Information | **Mandatory** | `GET /v1/info` | Auto |
| 07 | Token State Check | Optional | `POST /v1/checkstate` | Auto (default on) |
| 08 | Fee Return | Optional | (via NUT-05 melt response) | Auto (default on) |
| 09 | Signature Restore | Optional | `POST /v1/restore` | Auto (default on) |
| 10 | Spending Conditions | Optional | (via NUT-03 swap verification) | Auto (default on) |
| 11 | P2PK | Optional | (via NUT-03/05 verification) | Auto (default on) |
| 12 | DLEQ Proofs | Optional | (in BlindSignature responses) | Auto (default on) |
| 13 | Deterministic Secrets | Optional | — (wallet-side; mint via NUT-09) | Wallet crate |
| 14 | HTLCs | Optional | (via NUT-03/05 verification) | Auto (default on) |
| 15 | Multi-Path Payments | Optional | (via NUT-05 melt options) | Backend-configured |
| 16 | Animated QR | Optional | — (wallet-side) | Not implemented |
| 17 | WebSocket Subscriptions | Optional | `WS /v1/ws` | Backend-configured |
| 18 | Payment Requests | Optional | — (wallet-side) | Wallet crate |
| 19 | Cached Responses | Optional | (idempotency layer) | Default on (cdk-mintd) |
| 20 | Signature on Mint Quote | Optional | (via NUT-04 mint request) | Auto (default on) |
| 21 | Clear Authentication | Optional | (auth header validation) | Explicit config |
| 22 | Blind Authentication | Optional | (auth header validation) | Explicit config |
| 23 | BOLT11 Method | Optional | (NUT-04/05 with method=bolt11) | Backend-configured |
| 24 | HTTP 402 | Optional | — (wallet-side) | Not implemented |
| 25 | BOLT12 Method | Optional | (NUT-04/05 with method=bolt12) | Backend-configured |
| 26 | Bech32m Payment Requests | Optional | — (wallet-side) | Wallet crate |
| 27 | Nostr Mint Backup | Optional | — (wallet-side) | Wallet crate |
| 28 | P2BK | Optional | — (transparent, standard P2PK) | Auto (via NUT-11) |
| 29 | Batched Mint | Optional | `POST /v1/mint/{m}/batch` | Auto (default on) |
| 30 | Onchain Method | Optional | (NUT-04/05 with method=onchain) | Not implemented |

## Complete Mint HTTP API Surface

| Endpoint | Method | NUT | Purpose |
|----------|--------|-----|---------|
| `/v1/keys` | GET | 01 | Active keysets with public keys |
| `/v1/keysets` | GET | 02 | All keyset metadata |
| `/v1/keys/{keyset_id}` | GET | 02 | Keys for specific keyset |
| `/v1/swap` | POST | 03 | Swap/split tokens |
| `/v1/mint/quote/{method}` | POST | 04 | Request mint quote |
| `/v1/mint/quote/{method}/{quote_id}` | GET | 04 | Check mint quote state |
| `/v1/mint/{method}` | POST | 04 | Execute mint (get signatures) |
| `/v1/mint/{method}/batch` | POST | 29 | Batch mint multiple quotes |
| `/v1/melt/quote/{method}` | POST | 05 | Request melt quote |
| `/v1/melt/quote/{method}/{quote_id}` | GET | 05 | Check melt quote state |
| `/v1/melt/{method}` | POST | 05 | Execute melt (pay invoice) |
| `/v1/info` | GET | 06 | Mint information and capabilities |
| `/v1/checkstate` | POST | 07 | Check proof states |
| `/v1/restore` | POST | 09 | Restore blind signatures |
| `/v1/ws` | WS | 17 | WebSocket subscriptions |

## Ecosystem Implementation Status

| NUT | Nutshell (Python) | cdk-mintd (Rust) | Nutmix (Rust) |
|-----|-------------------|------------------|---------------|
| 07 | ✓ | ✓ | ✓ |
| 08 | ✓ | ✓ | ✓ |
| 09 | ✓ | ✓ | ✗ |
| 10 | ✓ | ✓ | ✓ |
| 11 | ✓ | ✓ | ✓ |
| 12 | ✓ | ✓ | ✓ |
| 14 | ✓ | ✓ | — |
| 15 | ✓ | ✓ | — |
| 17 | ✓ | ✓ | — |
| 19 | — | ✓ | — |
| 20 | ✓ | ✓ | — |
| 21 | ✓ | ✓ | — |
| 22 | ✓ | ✓ | — |
| 29 | — | ✓ | — |

## Spec Evolution Timeline

| Date | Change | Impact |
|------|--------|--------|
| Jul 2024 | Token V4/CBOR (`cashuB`) | New default serialization |
| Jun 2024 | Fees added to NUT-02 | Economic model change |
| Jan 2026 | Keyset ID V2 (prefix `01`) | Unambiguous keyset identification |
| Jan 2026 | NUT-13 HMAC-SHA256 derivation | Deterministic secrets for V2 keysets |
| Feb 2026 | NUT-21/22 auth finalized | Access control layer |
| Mar 2026 | NUT-23/25 payment method refactor | Modular payment methods |
| May 2026 | NUT-20 message signing update | Domain-separated, length-framed |
| May 2026 | NUT-30 onchain method | Bitcoin L1 support (draft) |

## Governance

- Repository: `github.com/cashubtc/nuts`
- Process: GitHub PRs, discussed, merged by maintainers (no formal BIP-style process)
- Classification: mandatory vs optional only (no draft/final/deprecated lifecycle)
- Breaking changes: coordinated across implementations, version bytes distinguish old/new
- Maintainer: callebtc (Calle)
- Major contributors: davidcaseria, thesimplekid, Egge21M, robwoodgate

## Test Vectors

Official vectors at `cashubtc/nuts/tests/` for: 00, 01, 02, 11, 12, 13, 18, 20, 26, 27, 28, 29

## See Also

- [[cashu-nut-compliance-checklist|Cashu NUT Compliance Checklist]] — detailed requirements per NUT
- [[bitcoin-lightning-mint-operations|Bitcoin / Lightning / Mint Operations]] — running CDK in production

## Sources

- [Mandatory NUT Specs 00-06](../../raw/articles/2026-06-05-cashu-nuts-mandatory-specs-00-06.md)
- [Optional NUT Specs 07-17](../../raw/articles/2026-06-05-cashu-nuts-optional-specs-07-17.md)
- [Recent NUT Specs 18-30](../../raw/articles/2026-06-05-cashu-nuts-optional-specs-18-30.md)
- [CDK NUT Compliance Matrix](../../raw/articles/2026-06-05-cashu-cdk-nut-compliance-matrix.md)
