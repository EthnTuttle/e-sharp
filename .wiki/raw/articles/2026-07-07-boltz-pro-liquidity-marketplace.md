---
title: "Boltz Pro — Lightning Liquidity Marketplace with Negative Fees"
source: https://blog.boltz.exchange/p/boltz-pro-launches-out-of-beta-stack
type: article
tags: [boltz, liquidity-marketplace, negative-fees, node-operators, channel-management]
ingested: 2026-07-07
confidence: high
summary: "Boltz Pro (launched June 2025) introduces a liquidity marketplace with negative fees — node operators earn sats by swapping in directions that help rebalance Boltz's own liquidity. Programmatic access via gRPC/CLI, dynamic rates based on real-time liquidity needs."
---

# Boltz Pro — Lightning Liquidity Marketplace with Negative Fees

## Overview

Boltz Pro (pro.boltz.exchange) launched out of beta in June 2025, introducing a marketplace model where Lightning node operators can **earn fees** instead of paying them — by providing liquidity in directions Boltz needs.

## Negative Fee Mechanism

Traditional swap services charge users. Boltz Pro inverts this when the service needs rebalancing:

- **Boltz needs inbound**: Operators with excess outbound do reverse swaps → earn sats
- **Boltz needs outbound**: Operators with excess inbound do submarine swaps → earn sats
- **Neutral periods**: Standard fees apply (0.1-0.5%)

Dynamic rates update based on Boltz's real-time liquidity position. Operators can monitor rates via:
- Web interface at pro.boltz.exchange
- Telegram bot notifications
- gRPC API for programmatic monitoring

## Target Users

1. **Routing node operators** with excess inbound liquidity (common for well-connected nodes)
2. **Professional node managers** operating external infrastructure
3. **Arbitrageurs** monitoring fee rate differentials
4. **Automated systems** that swap based on fee thresholds

## Programmatic Access

- **gRPC interface**: For automated swap execution
- **CLI tools**: For scripted operations
- **Fee rate monitoring**: Subscribe to rate changes
- **Threshold triggers**: Execute swaps only when fees are favorable (or negative)

## Economic Model

This creates a **two-sided marketplace**:
- Retail users pay standard fees for convenience
- Professional operators earn by providing liquidity when Boltz needs it
- Net effect: Boltz maintains balanced liquidity at lower cost than acquiring it themselves

## Implications for Channel Management

For e# (ehash) context:
- A mining pool mint receiving frequent Lightning payments will have excess inbound
- Boltz Pro could allow earning from that excess (reverse swaps at negative fees)
- Automated integration via gRPC + threshold monitoring
- Complements (doesn't replace) standard autoswap for basic rebalancing

## Timeline
- Beta launch: ~early 2025
- GA launch: June 2025
- Current: Active at pro.boltz.exchange

## See Also
- Boltz Client autoswap for basic automated rebalancing
- LSP economics and fee models (existing wiki)
- Spark.money liquidity marketplace (existing wiki comparison)
