---
title: "Channel Factories, Spillman Channels, and Lightning Scaling"
type: concept
tags: [channel-factories, spillman, superscalar, ark, covenants, scaling]
created: 2026-06-21
updated: 2026-06-21
confidence: high
sources:
  - raw/articles/2026-06-21-channel-factories-spillman-superscalar.md
---

# Channel Factories, Spillman Channels, and Lightning Scaling

Channel factories are multi-party funding constructions that open multiple Lightning channels from a single on-chain transaction, reducing LSP costs by 90%+. Several designs exist ranging from immediately implementable (SuperScalar) to requiring soft forks (CTV timeout trees).

## Spillman Channels (2013)

The first practical Bitcoin payment channel — a one-way, time-locked construction.

**Mechanism**:
1. Sender funds 2-of-2 multisig on-chain
2. Pre-signed refund tx with nLockTime protects sender
3. Sender creates incrementally-updated settlement txs shifting value to receiver
4. Receiver settles before timeout; sender reclaims after timeout if receiver absent

**Limitations**: One-way only, timelock expiry risk, tx malleability (pre-SegWit), limited lifetime.

**Evolution**: Spillman → CLTV channels → Decker-Wattenhofer duplex → Poon-Dryja (Lightning) → Eltoo/LN-Symmetry

**Modern relevance**: ZmnSCPxj's SuperScalar includes optional "Spillman-style simplex channels" for efficient cooperative closes in one-way LSP-to-user liquidity flows.

## Channel Factories (General)

**Architecture**: Shared on-chain UTXO → off-chain allocation layer → bilateral LN channels

**Original result** (Burchert-Decker-Wattenhofer 2017): 20 users, 190 channels from ~10x-larger single tx = **19x efficiency gain** per channel.

**Cost reduction**: "90% or more" under ideal conditions.

**Fundamental challenge**: "The chance of a participant becoming unresponsive approaches 100% as the number of participants increases" — cooperative closure becomes impractical at scale.

## SuperScalar (ZmnSCPxj, November 2024)

Designed for the **LSP topology** (one operator + many users). **Requires NO consensus changes.**

### Three-Layer Architecture

```
Root:         Timeout-tree (n-of-n multisig, expires monthly)
Intermediate: Decker-Wattenhofer duplex (LSP + subtree users, rebalancing)
Leaf:         Standard LN-Penalty channels (user ↔ LSP)
```

### Key Properties

- LSP cannot steal funds
- No soft fork needed
- Users can be "fairly regularly offline"
- Users receive remaining funds if LSP times out
- Entire factory = single UTXO
- Monthly rollovers via Lightning self-payments into new positions
- **Laddering**: overlapping factories with staggered timeouts

### Pluggable Factory BOLT Spec

ZmnSCPxj proposed BOLT modifications allowing existing LN software to manage factory channels via plugin:
- Factory operations parallel splicing (code reuse)
- Factory channels resemble zero-conf channels (more code reuse)
- Deliberately excludes announcements to accelerate adoption

### Status

Proposal/specification stage. Single-vendor implementable. No production deployment yet.

## Ark Protocol

Uses trees of pre-signed off-chain transactions with a central ASP (Ark Service Provider).

**Key differences from traditional factories**:
- vTXOs (virtual UTXOs) instead of channels
- Periodic rounds with all-party signing
- Built-in expiration + refresh mechanism
- Weaker trust model (receivers must trust sender re: double-spend)

**Ark as channel factory** (Pickhardt, January 2026): Batch channel opens/closes/splices using Ark's vTXO structure.

**Implementation status**: Arkade and Second (formerly Bark) live on Bitcoin mainnet (2026).

**Capital cost**: ~0.125% per-tx at 1.5% annual interest — 50x higher than median LN routing fees.

## Covenant Opcodes

| Opcode | Factory Use | Soft Fork Status |
|--------|------------|-----------------|
| OP_CTV (BIP-119) | Non-interactive timeout trees ("millions of channels" from 1 tx) | No activation timeline |
| APO (BIP-118) | LN-Symmetry; rebindable signatures for factory state | No activation timeline |
| OP_CSFS (BIP-348) | CTV+CSFS emulates APO | BIP merged Dec 2024 |
| OP_EVICT | Dynamic participant removal | Early proposal |

**Political reality**: No consensus on activation as of mid-2026.

### What Works Without Soft Forks

| Design | Status |
|--------|--------|
| SuperScalar | Implementable by single team |
| Ark (basic) | Mainnet (Arkade, Second) |
| Pluggable factory BOLT | Proposed, designed for adoption |
| Traditional factories | Theoretically possible but impractical |

## Cost Reduction Summary

| Construction | Available | Reduction | Limitation |
|--------------|-----------|-----------|------------|
| Individual channels | Now | Baseline | High per-user on-chain cost |
| Splicing | Now (LDK v0.2) | ~2-5x (fewer opens) | Per-splice still costs mining fee |
| SuperScalar | Implementable | 5-20x | Coordination overhead |
| Ark-as-factory | Mainnet | Variable | Capital-intensive |
| CTV timeout trees | Needs soft fork | 90-99% | No timeline |

## Relevance to e# (LSP Context)

| Horizon | Best Approach |
|---------|--------------|
| **Now** | LSPS1 channel purchase + splicing for resize |
| **Near-term** | SuperScalar if/when someone implements it (designed for LSP topology) |
| **Long-term** | CTV timeout trees (transformative but requires soft fork) |

Spillman channels specifically relevant if e# pushes one-way liquidity to miners (payout channels where value only flows LSP → miner).

## See Also

- [[lsps-protocol-stack]] — Current standard for LSP liquidity provisioning
- [[ldk-splicing-status]] — Splicing as intermediate scaling step
- [[lsp-economics-and-fee-models]] — Why cost reduction matters (LSP sustainability)
- [[lsp-landscape-and-market]] — How factories fit in the broader evolution
- [[ark-protocol-and-vtxos]] — Ark as an alternative L2 (VTXOs, shared UTXOs, no channels)
- [[bark-melt-integration]] — Concrete ehash integration with Bark (the leading Ark implementation)
