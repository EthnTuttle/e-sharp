---
title: "LSP Landscape and Market Evolution"
type: concept
tags: [lsp, market, history, consolidation, splicing, liquidity-ads]
created: 2026-06-21
updated: 2026-06-21
confidence: medium
sources:
  - raw/articles/2026-06-21-lsp-landscape-evolution.md
  - raw/articles/2026-06-21-phoenix-splicing-lsp-architecture.md
  - raw/articles/2026-06-21-liquidity-ads-bolt-878.md
---

# LSP Landscape and Market Evolution

## Historical Arc

| Era | Period | Model |
|-----|--------|-------|
| Manual | 2018-2019 | Users manage channels, rebalance manually |
| First LSPs | 2019-2020 | Breez, Phoenix automate channel opening |
| Standardization | 2022-2024 | LSPS working group (~130 members) |
| Splicing revolution | 2023-2025 | Single dynamic channel per user |
| Consolidation | 2024-2026 | Shutdowns (Voltage, Mutiny), diversification |

## Five Competing Approaches (2026)

1. **Swap-based** (Breez SDK Liquid): LN ↔ Liquid submarine swaps. No channels to manage.
2. **Splicing-based** (Phoenix/ACINQ): Single dynamic channel, resized on-the-fly via BLIP36.
3. **Modular libraries** (LDK + lightning-liquidity): Standard LSPS protocols, BYO integration.
4. **Managed enterprise** (Lightspark Grid): Full-service infrastructure + UMA protocol.
5. **Layer 2 protocols** (Spark): New L2 bypassing Lightning's liquidity constraints entirely.

## The ACINQ vs. LSPS Split

Two philosophically different approaches:
- **LSPS** (Breez, Zeus, LDK ecosystem): Standardize "LSP as separate service" with interoperable APIs
- **ACINQ/Phoenix**: Absorb LSP functionality into the wallet/node protocol itself (splicing + liquidity ads + BLIP36)

Phoenix does NOT use LSPS specs — they use native protocol extensions. This means their approach is wallet-specific rather than interoperable across wallets.

## Adjacent/Competing Technologies

| Technology | Relationship | Status (2026) |
|-----------|-------------|---------------|
| Liquidity Ads (BOLT #878) | Decentralizes liquidity provision via gossip | Eclair production, CLN experimental |
| Splicing | Transforms LSP architecture (1 UTXO/user) | Cross-impl interop achieved |
| Channel Factories | 90%+ on-chain reduction (requires covenants) | Theoretical |
| Submarine Swaps | Rebalancing complement (being obsoleted by splicing) | Production (Loop, Boltz) |
| Lightning Pool | Centralized liquidity marketplace | Production (Lightning Labs) |
| Magma/Amboss | P2P channel marketplace | Production |

## Liquidity Ads: The Decentralized Alternative

BOLT PR #878 (`option_will_fund`): Any node can advertise willingness to lease funds via gossip.
- Dual fee structure: base + proportional
- CSV timelock enforcement (trustless)
- Integrated with v2 channel protocol (dual-funding)
- Key advantage: No centralized intermediary, censorship-resistant
- Key limitation: No JIT onboarding flow, no mobile wallet support

## Key Trends

1. **LSPS specs matured and frozen** (Jan 2025): bLIPs 50/51/52/55 are the standard
2. **Splicing enables dynamic provisioning** without new channels (reduces on-chain costs dramatically)
3. **Market consolidating** around providers with alternative revenue streams
4. **Breez diversifying** away from pure Lightning LSP toward Liquid + Spark
5. **Protocol absorbing LSP functions**: Liquidity ads + splicing could eventually make dedicated LSPs optional for established users
6. **New user onboarding** still requires LSP-like services (can't get first inbound capacity without help)

## Criticisms

- **Privacy**: LSP sees all user payments (negates onion routing benefits)
- **Centralization**: Capital requirements create practical concentration
- **Vendor lock-in**: On-chain switching costs, proprietary bundling
- **Single point of failure**: LSP offline = user loses Lightning connectivity
- **Censorship surface**: Concentrated routing through known entities

## See Also

- [[lsps-protocol-stack]] — Protocol details
- [[lsp-economics-and-fee-models]] — Sustainability analysis
- [[lsp-trust-privacy-tradeoffs]] — Detailed criticism analysis
- [[bolt12-vs-lnurl-receive-rails]] — e#'s current payment receiving architecture
