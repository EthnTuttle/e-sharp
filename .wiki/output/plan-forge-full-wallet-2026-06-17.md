---
title: "Plan: Full Wallet Integration into ehash-forge"
type: plan
format: roadmap
sources:
  - wiki/concepts/cashu-nut-compliance-checklist.md
  - wiki/concepts/share-tokenization-landscape.md
  - wiki/references/cashu-nut-specification-reference.md
generated: 2026-06-17
---

# Plan: Full Wallet Integration into ehash-forge

> Generated from [e# repo wiki](.wiki/_index.md) (6 articles consulted)

## Executive Summary

Make ehash-forge a complete standalone wallet GUI — key management, token minting
(NUT-20 signed quote redemption), send, receive — using ehash-cli as a library.
No new crate; pragmatic extension. Establishes the pattern mobile can follow later.

## Architecture Decision

**Context**: ehash-cli already exports all wallet operations as library functions.
Forge already imports ehash-cli for melt. NUT-20 signing is fully implemented
(mint binds hpub at quote creation, CDK verifies BIP-340 on redemption, CLI signs).

**Decision**: Extend forge's use of ehash-cli directly. No new `ehash-wallet` SDK
crate until mobile actually needs trait-based storage/transport abstractions.

**Consequences**: Fastest path to value. Mobile reuse comes free via the same library
imports through UniFFI when needed.

## Implementation Phases

### Phase 1: Wallet Key Management
- Load/generate/import keypair via existing `ehash_cli::wallet::*`
- Derive hpub automatically; remove manual hpub from settings
- Onboarding UI when no wallet.json exists

### Phase 2: Token Minting (Quote Redemption)
- Poll PAID quotes via NUT-28 authenticated endpoint
- Redeem via `MintRedeemer::mint_tokens()` with NUT-20 signing
- Store new proofs in TokenStore

### Phase 3: Send & Receive Tokens
- Send: export proofs as cashuB token string
- Receive: import + swap at mint for anti-double-spend
- Both use existing `ehash_cli::{send,receive}::execute()`

### Phase 4: UI Polish
- Tab reorganization, wallet overview, hpub display, key backup

## Mobile Reuse Path

ehash-cli library provides all wallet logic as pure Rust async functions.
Mobile calls same functions through ehash-mobile-core (UniFFI boundary).
Extract `ehash-wallet` crate with traits only when mobile needs different
storage (Android Keystore) or transport (Iroh proxy).

## Sources Consulted

- [Cashu NUT Compliance Checklist](../wiki/concepts/cashu-nut-compliance-checklist.md) — NUT-20 already implemented
- [Cashu NUT Specification Reference](../wiki/references/cashu-nut-specification-reference.md) — NUT-20 CDK auto-support
- [Share Tokenization Landscape](../wiki/concepts/share-tokenization-landscape.md) — ehash quote model context
- [BIP-322 Signing for OCEAN](../wiki/concepts/bip-322-signing-for-ocean.md) — BIP-340 Schnorr infrastructure
- [Ecash Mint DoS Threat Model](../wiki/concepts/ecash-mint-dos-threat-model.md) — NUT-20 as defense-in-depth
- [ADR: ehash Mobile App](../output/adr-ehash-mobile-app-2026-06-06.md) — mobile architecture decisions
