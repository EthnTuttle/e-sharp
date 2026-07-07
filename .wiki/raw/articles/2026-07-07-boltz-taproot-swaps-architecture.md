---
title: "Boltz Taproot Swaps — Architecture & Privacy Model"
source: https://blog.boltz.exchange/p/introducing-taproot-swaps-putting
type: article
tags: [boltz, taproot, musig2, schnorr, privacy, atomic-swap]
ingested: 2026-07-07
confidence: high
summary: "Technical architecture of Boltz's Taproot swap implementation — MuSig2 cooperative key-path spending for privacy/efficiency, immediate cooperative refunds eliminating timelock waits, extended timeout windows (7 days), and Schnorr signature size savings (~10% fee reduction)."
---

# Boltz Taproot Swaps — Architecture & Privacy Model

## Motivation

Pre-Taproot submarine swaps revealed HTLC scripts on-chain, making swaps identifiable and more expensive. Taproot's key-path/script-path split solves both problems.

## Key-Path Spending (Cooperative)

When both parties cooperate (the happy path for ~99% of swaps):
- Aggregate public key computed via MuSig2 (2-of-2)
- Single 64-byte Schnorr signature produced cooperatively
- On-chain transaction looks identical to a regular single-sig P2TR spend
- No script revealed, no preimage visible on-chain
- ~10% fee savings vs legacy script reveals

### Privacy Implications
- Successful swaps are **indistinguishable from regular payments** on-chain
- Chain analysis cannot identify atomic swap transactions in cooperative case
- Only script-path (failure/dispute) reveals swap structure

## Script-Path Spending (Non-Cooperative)

When cooperation fails (timeout, service unavailability):
- Taproot script tree contains HTLC conditions
- Claim: signature + preimage + script + control block
- Refund: signature + timelock satisfaction + script + control block
- More expensive than key-path but fully trustless

## Immediate Cooperative Refunds

**Before Taproot**: Failed swaps required waiting for timelock expiry (1-4 days)
**With Taproot**: Server can cooperatively sign a refund immediately via key-path

This eliminates the worst UX problem of submarine swaps — locked funds during failures.

## Extended Timeout Windows

- Pre-Taproot: 1-4 day timelocks (short to limit user lockup pain)
- Post-Taproot: 7-day timelocks possible (cooperative refund means users don't wait)
- Longer timeouts → more routing attempts → higher success rates for Lightning payments
- Particularly benefits large payments requiring multi-path routing

## Efficiency Gains

| Metric | Legacy (P2WSH) | Taproot (key-path) |
|--------|----------------|-------------------|
| Signature size | 72 bytes (DER-encoded ECDSA) | 64 bytes (Schnorr) |
| Script revelation | Always (witness) | Never (cooperative) |
| Witness data | Script + signatures + preimage | Single signature |
| Fee savings | Baseline | ~10% reduction |

## Extensibility

Taproot's multi-script tree design enables future improvements:
- Covenants (when available) for advanced spend conditions
- Additional spending paths without increasing cooperative-case costs
- Only executed scripts consume chain space (unexecuted paths hidden)

## Implementation Details

### MuSig2 Protocol
- Tagged hash formula for P2TR address derivation
- Tweaked public keys aggregated from both parties
- Two-round nonce exchange + partial signature aggregation
- Reference implementation in boltz-core TypeScript library

### Claiming Mechanics
- Cooperative: single aggregated Schnorr signature (key-path)
- Non-cooperative claim: signature + preimage + script + control block
- Non-cooperative refund: signature + timelock + script + control block
- Legacy output support maintained (P2SH-nested P2WSH, P2WSH) for backward compat

## See Also
- Boltz swap lifecycle protocol mechanics
- Boltz security model and trust assumptions
- BIP 340 (Schnorr signatures), BIP 341 (Taproot), BIP 327 (MuSig2)
