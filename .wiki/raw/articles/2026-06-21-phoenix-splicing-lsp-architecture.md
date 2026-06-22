---
title: "Phoenix Splicing Architecture: 3rd-Generation LSP Model"
source: https://acinq.co/blog/phoenix-splicing-update
type: article
tags: [phoenix, acinq, splicing, lsp, architecture, fees]
date: 2026-06-21
confidence: medium
summary: "ACINQ's Phoenix wallet transition from multi-channel (2nd gen) to single dynamic channel via splicing (3rd gen), with detailed fee structure comparison and architectural rationale."
---

# Phoenix Splicing Architecture

Published July 11, 2023 (updated December 15, 2023). ACINQ (the largest non-custodial Lightning wallet provider) documented their generational shift from multi-channel to single-channel-per-user architecture using splicing.

## Generational Model

### 1st Generation: Manual Channel Management
Users manually open/close channels, set fees, rebalance. Unusable for normal users.

### 2nd Generation: Automated Channel Management (Previous Phoenix)
Wallet manages channels automatically, opens new channels as needed. Problems:
- **Channel proliferation**: Users accumulate dozens of channels (especially "stack-only" receive-heavy use cases)
- **Unpredictable fees**: 1% + 3,000 sat minimum per channel open; users can't predict costs
- **Scattered liquidity**: Balance fragmented across N UTXOs, some channels too small to be useful
- **Provider risk**: LSP bears future closure costs that may not be recovered from initial fee

### 3rd Generation: Single Dynamic Channel via Splicing (Current Phoenix)
One channel per user, dynamically resized via splicing. All operations (receive, send, deposit, withdraw) modify the same channel.

## Splicing Mechanics

- Channel resized without closing/reopening
- All inbound capacity consolidates in one channel
- Each splice operation priced at **current mining costs** — no need to price in future risk
- Combined with dual-funding for zero-conf operations after initial confirmation
- Uses quiescence protocol for uninterrupted payments during splice operations

## Fee Structure Comparison

| Operation | 2nd Gen (Before) | 3rd Gen (After) |
|-----------|-----------------|-----------------|
| Sending via Lightning | 0.05% - 0.5% variable | 0.4% flat |
| Receiving via Lightning | 1% (min 3,000 sat) per new channel | Free |
| On-chain deposit | Complex | Mining fees + 1,000 sat one-time |
| On-chain withdrawal | Not directly supported | Mining fees only (splice-out) |

Under optimal conditions, deposit costs dropped to under 500 sat (from 3,000 sat minimum).

## Key Economic Insight

> "Adding or removing funds to the channel doesn't add future risk and can be priced at current cost."

Splicing eliminated the need to price in unpredictable channel lifecycle risk. The 2nd-gen 1% fee was a risk premium for unknown future closure costs. With splicing, each operation is self-contained.

## Swap-In (On-Chain → Off-Chain)

Inspired by "swap-in-potentiam" proposals:
- Zero-confirmation deposits that remain Phoenix-controlled throughout
- Funds splice into existing channel once confirmed
- Eliminates need for separate submarine swap services

## Splice-Out (Off-Chain → On-Chain)

- Users set custom feerate for withdrawals
- Fees can be RBF bumped post-broadcast
- No intermediary required — trustless direct withdrawal

## User Control Improvements

- Fees displayed in advance before any operation
- Users set maximum acceptable fees for channel management
- Automatic retry mechanisms with fee escalation
- Single UTXO per user simplifies backup and recovery

## Implications for LSP Model

ACINQ claimed "all wallets will eventually implement" splicing. The shift means:
1. LSPs no longer need to manage multiple channels per user
2. Liquidity provisioning becomes dynamic (splice-in when user needs inbound)
3. On-chain fee exposure is per-operation, not per-channel-lifetime
4. User experience approaches custodial simplicity without custodial trust

## BLIP36: On-the-Fly Funding

Phoenix v2.4.0 / phoenixd v0.4.0 (October 2024) added BLIP36 support:
- When a payment arrives and client needs more inbound liquidity, LSP dynamically splices in funds
- Uses liquidity advertisements + dual-funding OR splicing
- Eclair enforces minimum feerates for these operations to prevent griefing

## phoenixd

Phoenix's server daemon (phoenixd) exposes the same architecture via HTTP API:
- v0.7.3 (March 2026) is the latest
- Provides LSP functionality accessible to applications
- Same splicing-based single-channel model

## Contrast with LSPS Approach

Phoenix/ACINQ does NOT use the LSPS specification family. Instead they use:
- Native protocol extensions (splicing + liquidity ads)
- BLIP36 for on-the-fly funding
- Custom client-server protocol (phoenixd HTTP API)

This represents a philosophical split: LSPS standardizes the "LSP as separate service" model, while Phoenix absorbs LSP functionality into the wallet/node protocol itself.
