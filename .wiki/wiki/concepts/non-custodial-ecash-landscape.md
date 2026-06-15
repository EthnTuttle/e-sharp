---
title: "Non-Custodial Ecash Landscape: Trust Spectrum Analysis"
type: concept
tags: [ecash, non-custodial, trust-model, spillman, TEE, fedimint, statechains, ark, comparison]
created: 2026-06-06
updated: 2026-06-06
confidence: high
sources:
  - 2026-06-06-spillman-ecash-non-custodial-credit
  - 2026-06-06-tftc-non-custodial-ecash-tee-enclaves
  - 2026-06-06-ark-labs-virtual-channels-spillman
  - 2026-06-06-nimdolf-mint-delegation-liveness
---

# Non-Custodial Ecash Landscape: Trust Spectrum Analysis

Multiple approaches exist to reduce or eliminate custody in ecash systems. As of mid-2026, two primary tracks are actively developed (Spillman channels and TEE enclaves), with several adjacent protocols offering different tradeoffs.

## Trust Spectrum

| Approach | Custody Model | Trust Assumption | Failure Mode | UX Complexity |
|----------|--------------|-----------------|--------------|---------------|
| On-chain Bitcoin | Full self-custody | Miners include TX | Censorship (temp) | High |
| **Spillman Ecash** | Self-custody, seconds exposure | Mint honest during swap | Loss = 1 TX value | Low (no node) |
| Statechains (Mercury) | Self-custody with blind cosigner | Server won't collude with prior owner | Double-spend | Medium |
| Ark (VTXOs) | Self-custody with ASP | ASP liveness for timely exit | Forced on-chain unwind | Medium |
| TEE Enclaves | Hardware-enforced isolation | Hardware manufacturer + code audit | DoS (mint shuts down) | Low |
| Fedimint | Federated custody (m-of-n) | Threshold of guardians honest | Threshold compromise | Low |
| Vanilla Cashu | Full custody by single mint | Mint won't rug | Total loss | Lowest |

## Detailed Comparison

### Spillman Channel Ecash (Luke Childs, 2024)

- **Mechanism**: 2-of-2 MuSig2 multisig with nLockTime refund; incremental state updates
- **Strengths**: Pure cryptographic trust (no hardware), minimal on-chain footprint, no node/liveness required
- **Weaknesses**: Send-only (can't trustlessly receive), monthly on-chain renewal, MuSig2 nonce management at scale
- **Status**: NUT-XX spec open (PR #296), working demo (1,000 payments tested)

### TEE Enclave Ecash (Calle, May 2026)

- **Mechanism**: Mint keys generated inside hardware enclave, never extractable
- **Strengths**: Full send+receive, no protocol changes needed, operator cannot rug
- **Weaknesses**: Hardware trust (enclave vendor), DoS still possible, operational complexity
- **Status**: Internal demos confirmed, no public spec yet

### Fedimint (Federation Model)

- **Mechanism**: m-of-n guardian threshold managing shared mint
- **Strengths**: Reduces single-point-of-failure, well-tested code, active ecosystem
- **Weaknesses**: Still custodial (just distributed), federation governance complexity
- **Status**: Production-ready, multiple wallets (Fedi, Harbor)

### Statechains / Mercury Layer

- **Mechanism**: Off-chain UTXO ownership transfer using blind co-signing with key share updates
- **Strengths**: Server never learns UTXO details, instant transfer, unilateral exit
- **Weaknesses**: Fixed-denomination UTXOs only (no partial spend), requires client-side validation
- **Status**: Operational (Mercury Layer)

### Ark Virtual Channels

- **Mechanism**: VTXOs in shared UTXOs with timelocked exit paths
- **Strengths**: No inbound liquidity needed, offline receive, unilateral exit
- **Weaknesses**: ASP liveness assumption, regular round participation needed
- **Status**: arkd v0.4+ with virtual channels

## Complementary Protocol: Nimdolf

Luke Childs' Nimdolf protocol addresses the liveness failure mode across all these approaches:
- Reserves held in Taproot outputs with timelocked delegate paths
- Creates 1-of-n liveness: if any delegate mint stays live, all users can redeem
- Complements Spillman channels (custody protection) with liveness protection

## For ehash Context

The mining payout use case is unusual because miners primarily **receive** tokens (from share submission), not spend them. This inverts the Spillman assumption. Relevant approaches:
- **Vanilla Cashu** (current ehash-mint): Simple, proven, but custodial
- **TEE enclaves**: Would work for both send+receive without protocol changes
- **Reverse Spillman** (mint→miner): Possible but adds complexity; miner must close before expiry
- **Fedimint**: Could distribute trust across pool operators

## See Also

- [[spillman-ecash-non-custodial-protocol]] — detailed Spillman channel protocol
- [[ecash-mint-dos-threat-model]] — mint failure modes
- [[share-tokenization-landscape]] — ecash in mining context
