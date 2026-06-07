---
title: "Cashu NUT Conformance Testing and Interoperability Validation"
source: https://github.com/cashubtc/nuts/tree/main/tests + https://github.com/cashubtc/cdk
type: article
tags: [cashu, NUT, testing, conformance, interoperability, test-vectors, CI]
created: 2026-06-05
summary: "How to validate Cashu mint NUT compliance: official test vectors (12 NUTs covered), CDK integration test architecture, cross-implementation CI with Nutshell, and the testing gap (no standalone conformance tool exists)."
confidence: high
---

# Cashu NUT Conformance Testing and Interoperability

Source: cashubtc/nuts/tests + cashubtc/cdk integration tests (2026-06-05)

## Official Test Vectors

Test vectors exist in `cashubtc/nuts/tests/` for 12 of 31 NUTs:

| NUT | Coverage |
|-----|----------|
| 00 | hash-to-curve, blinded messages, blinded signatures, TokenV3 serialization, TokenV4 serialization |
| 01 | Key derivation validation |
| 02 | Keyset ID derivation (V1 and V2) |
| 11 | P2PK: multisig, SIG_INPUTS, SIG_ALL, HTLC extensions, valid/invalid examples |
| 12 | DLEQ proof generation and verification |
| 13 | Deterministic secret/blinding-factor derivation from BIP39 mnemonic (both protocol versions) |
| 18 | Payment request encoding (multiple transport types) |
| 20 | Quote signature generation and verification |
| 26 | Bech32m payment request encoding |
| 27 | Nostr backup event structure |
| 28 | P2BK shared secret derivation |
| 29 | Batch mint request/response |

Format: Markdown files with hex-encoded values, JSON structures, and base64-encoded tokens.

## CDK Integration Test Suite

Located at `crates/cdk-integration-tests/tests/`:

- **happy_path_mint_wallet.rs**: Core NUT-04/05/07 operations + WebSocket notifications
- Architecture: async Tokio, in-memory SQLite, BIP39 seeds, environment-based config
- Wallet restoration tests: 100-3000 proofs, counter gap handling
- Fake Lightning backend for deterministic testing
- 18 total test files: async melt, BOLT12, fees, swap flow, blind signature ordering, wallet saga sequences, onchain regtest

## Cross-Implementation Testing (CDK x Nutshell)

CDK's CI (`nutshell_itest.yml`) runs automated cross-implementation tests:

- Triggers: every push to main, PRs, releases
- Two jobs: (1) CDK mint ↔ Nutshell wallet, (2) Nutshell wallet integration
- Infrastructure: Nix + Docker containers for Nutshell services + Cachix caching
- Commands: `just test-nutshell` and `just nutshell-wallet-itest`
- Tests three operations: mint, swap, melt — validates fee deduction matches

The interop tests (`nutshell_wallet.rs`) validate:
- CDK mint serves tokens; Nutshell wallet consumes (and vice versa)
- Swap fee deduction (1 sat) matches between implementations
- Polling: 20 attempts x 500ms for payment confirmation

## Testing Gaps

**No standalone conformance tool exists.** There is no "run this binary against your mint URL to check compliance."

Testing approaches available:
1. Unit tests against official test vectors from `cashubtc/nuts/tests/`
2. CDK integration tests against the mint (same-implementation)
3. Cross-wallet testing with Nutshell via Docker (cross-implementation)
4. NUTs without test vectors (03, 04, 05, 06, 07, 08, 09, 10, 14, 15, 16, 17, 19, 21, 22, 23, 24, 25, 30) rely on integration testing only

## Path to Compliance for ehash-mint

1. **Unit tests**: Implement against all official test vectors (NUT-00, 01, 02, 11, 12, 13, 20, 29 are most relevant)
2. **Integration tests**: Use CDK's test infrastructure (already available since ehash-mint wraps CDK)
3. **Cross-wallet testing**: Set up Nutshell Docker container, validate mint/swap/melt interop
4. **Custom extension testing**: NUT-28 (ehash-mint's quote-by-pubkey) needs its own test suite since it's non-standard
