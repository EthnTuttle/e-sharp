---
title: "NUT-XX: Offline Spilman (unidirectional) channel"
source: https://github.com/cashubtc/nuts/pull/296
type: article
author: SatsAndSports
tags: [cashu, NUT, spillman, spilman, payment-channel, P2PK, NUT-11, specification]
summary: "Formal Cashu protocol specification for offline unilateral Spilman channels using NUT-11 P2PK spending conditions, enabling billions of micropayments through a single funding set."
ingested: 2026-06-06
confidence: high
---

# NUT-XX: Offline Spilman (unidirectional) channel

## Overview

A formal Cashu NUT specification (PR #296, opened October 14, 2025 by @SatsAndSports) implementing offline unilateral Spilman channels using NUT-11 (P2PK) spending conditions. This operates at the ecash token layer rather than the Bitcoin UTXO layer.

## Protocol Design

Alice and Bob set up a channel where Alice can decrease her balance and increase Bob's balance. After each update, Bob can verify the new balance without contacting the mint for every update.

### Key Properties

- **Billions of balance updates**: Each potentially millisat-sized, using only dozens of proofs prepared in advance
- **Blinded pubkey via P2BK (NUT-28)**: Extra privacy layer preventing mint correlation
- **Deterministic outputs**: Computed as a function of channel parameters to minimize bandwidth
- **Offline verification**: Receiver verifies without needing to contact the mint (via NUT-12 DLEQ proofs)
- **Server contacts mint only on close**: All intermediate updates are purely between Alice and Bob

## Distinction from Luke Childs' Proposal

This NUT-XX spec operates at a DIFFERENT layer than the Luke Childs proposal:

| Property | NUT-XX (this) | Luke Childs Proposal |
|----------|---------------|---------------------|
| Layer | Ecash token layer | Bitcoin UTXO layer |
| Funding | Cashu proofs (2-of-2 multisig via NUT-11) | On-chain 2-of-2 MuSig2 multisig |
| Settlement | Mint redeems proofs | On-chain transaction |
| Use case | Alice→Bob payments (any parties) | User→Mint credit redemption |
| Custody model | Tokens already custodial at mint | Removes custody from mint entirely |

## Implementation Status

- PR has 11 comments and remains open as of June 2026
- Depends on upstream CDK PR #1195 for SIG_ALL signature verification support
- Working demo: SatsAndSports/cdk PR#1 tested 1,000 micropayments through a single channel

## See Also

- [[spillman-ecash-non-custodial-protocol]] — the Bitcoin-layer approach
- [[cashu-nut-compliance-checklist]] — NUT ecosystem context
