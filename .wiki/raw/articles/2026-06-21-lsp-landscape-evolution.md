---
title: "LSP Landscape: History, Evolution, and Market Consolidation (2018-2026)"
source: https://blog.lopp.net/lightning-network-liquidity-management-guide/
type: article
tags: [lsp, history, evolution, market, consolidation, timeline]
date: 2026-06-21
confidence: medium
summary: "Historical timeline of Lightning Service Providers from manual channel management (2018) through standardization (2022-2024) to market consolidation (2025-2026), including key players, shutdowns, and the emergence of competing approaches."
---

# LSP Landscape: History and Evolution

## Pre-LSP Era (2018-2019): Manual Channel Management

Lightning Network mainnet launched in early 2018. Users managed channels entirely manually:
- Research nodes via web tools (Lightning Terminal, 1ML)
- Manually check fee policies and stability
- Open channels individually, pray for inbound liquidity
- Rebalancing via circular routes or bilateral swaps

### The Pain

Jameson Lopp's 2021 experience running a routing node (after 3+ years of tooling evolution):
- 6 months of optimization: earned 17,025 sats in fees, paid 31,897 sats in on-chain fees
- Net loss despite expert-level management
- Required "deep sea fishing" intuition about network payment flows

This demonstrated conclusively that normal users cannot realistically manage their own Lightning channels.

### Early Tools

- `rebalance-lnd` (Carsten Otto): Automated circular rebalancing
- `balanceofsatoshis` (Alex Bosworth): Swiss-army-knife node management
- `charge-lnd`: Dynamic fee adjustment

## First LSPs (2019-2020): Automated Channel Opening

### Breez (2019)
Arguably the first "Lightning Service Provider" — opened channels on behalf of users, introduced turbo/zero-conf channels concept. Users just received their first payment; Breez handled everything.

### ACINQ/Phoenix
Eclair Mobile with automated channel opening. Phoenix introduced the "2nd generation" model: wallet manages channels automatically, opens new ones as needed.

### Lightning Labs: Loop and Pool
- **Loop** (2019): Submarine swaps for liquidity management — swap on-chain for inbound capacity
- **Pool** (2020): Centralized marketplace connecting liquidity providers with seekers. 5-25 basis point fees.

### Key Innovation: Turbo/Zero-Conf Channels
Single-funded channels where the funder (LSP) provides initial funds before the open transaction confirms. Trust model: funder won't double-spend because they have economic stake. Standardized as BOLTs #910 (`option_zeroconf`).

## Standardization Era (2022-2024): LSPS Working Group

### Formation (May 2022)
- Initial commit to `BitcoinAndLightningLayerSpecs/lsp` repository
- ~130 members conducting bi-weekly conference calls (Thursdays, 14:00 UTC)
- Key participants: Synonym, Breez, C=, Bolt Observer, Blockstream, Boltz, Spiral, Mutiny, Lightning Labs, LNetwork+, Amboss

### Core Problem Being Solved
- Most self-custody wallets integrated only a single LSP → wallet lock-in
- Developers had to manage LSP relationships independently → capital requirements
- No standard API → duplicate engineering across every wallet-LSP pair

### Timeline

| Date | Milestone |
|------|-----------|
| May 2022 | Initial commit, project begins |
| June 2022 | Breez contributes their lspd specs as foundation |
| July 2022 | Channel request spec (johncantrell97) |
| August 2022 | JIT channel specs merged from Breez |
| October 2022 | Liquidity marketplace initial draft |
| April 2023 | LSPS0 transport layer protocol |
| May 2023 | LSPS0 Common Schemas |
| April 2024 | LSPS0 reaches "Stable" status |
| June 2024 | LSPS5 webhook registration added |
| October 2024 | Phoenix v2.4.0 adds BLIP36 on-the-fly funding |
| December 2024 | All specs finalized as bLIPs (50/51/52/55) |
| January 2025 | Repository archived; bLIP-only process |

### Key Achievement: Two Standards
1. **Standardized channel purchasing** (LSPS1): One protocol vs. multiple proprietary APIs
2. **Standardized JIT channels** (LSPS2): Instant onboarding without pre-existing channels

## Splicing Revolution (2023-2025): 3rd Generation

### Phoenix 3rd Gen (July 2023)
Single dynamic channel per user via splicing. Eliminated:
- Channel proliferation (dozens → one)
- Unpredictable fees (1% → current mining cost)
- Scattered liquidity (N UTXOs → 1 UTXO)
- Provider risk (unknown future costs → per-operation pricing)

### Cross-Implementation Interop
- CLN ↔ Eclair: November 2024 (initial), May 2025 (finalized)
- LDK: Full splicing support completed 2025
- Eclair #2861: Combined liquidity ads with on-the-fly funding via dual-funding/splicing

## Market Consolidation (2024-2026)

### Shutdowns
- **Voltage Flow 2.0** (September 2024): Dynamic channel creation service deprecated. "Static provisioning didn't serve seamless merchant experiences; liquidity lock-up issues; added application complexity."
- **Mutiny Wallet** (December 31, 2024): Used LDK + lightning-liquidity. Pivoted to OpenSecret (privacy) and Maple AI. "Cautionary tale about LSP economics."

### Survivors and Evolvers
| Provider | Model | Status (2026) |
|----------|-------|---------------|
| ACINQ/Phoenix | Splicing + liquidity ads (BLIP36) | Active, phoenixd v0.7.3 |
| Breez | Liquid swaps (deprecated Greenlight) + Spark L2 | Active, 75+ integrations |
| Olympus/Zeus | LSPS1/2 JIT + advance purchase | Active |
| Lightspark | Enterprise managed (Grid product) | Active, UMA protocol |
| LDK | Modular library (lightning-liquidity) | Active, v0.2.3 |

### Breez's Pivot
Deprecated Greenlight SDK (traditional Lightning LSP) in favor of:
- **Breez SDK Liquid**: Submarine swaps between Lightning and Liquid sidechain
- **Breez SDK Spark**: "Native Bitcoin Layer 2 with no minimum limits, instant settlement, multi-asset"
- Reasoning: traditional LSP model's capital inefficiency and fee environment sensitivity

## Current State: Five Competing Approaches (2026)

1. **Swap-based** (Breez SDK Liquid): Lightning ↔ Liquid submarine swaps. No channels to manage.
2. **Splicing-based** (ACINQ Phoenix): Single dynamic channel, resized on-the-fly. Most elegant UX.
3. **Modular libraries** (LDK + lightning-liquidity): Build-your-own with standard LSPS protocols.
4. **Managed enterprise** (Lightspark Grid): Full-service infrastructure for businesses.
5. **Layer 2 protocols** (Spark): Entirely new L2 bypassing Lightning's liquidity constraints.

## Key Insight: The Sustainability Question

The market consolidation (Voltage and Mutiny shutdowns) reveals that running an LSP is economically challenging:
- Capital lockup (millions in BTC sitting in channels)
- On-chain fee exposure (unpredictable channel open/close costs)
- Low routing revenue (17K sats/6 months even for experts)
- Support burden (users expect custodial-level reliability from non-custodial service)

Only providers with alternative revenue streams (ACINQ: enterprise/phoenixd, Breez: SDK licensing, Lightspark: enterprise fees) or protocol-level efficiencies (splicing, Liquid swaps) appear sustainable long-term.
