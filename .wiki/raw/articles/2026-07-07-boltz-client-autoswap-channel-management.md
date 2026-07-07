---
title: "Boltz Client Autoswap — Automated Channel Management"
source: https://blog.boltz.exchange/p/guide-how-to-use-boltz-clients-autoswap
type: article
tags: [boltz, autoswap, channel-management, liquidity, rebalancing, cln, lnd]
ingested: 2026-07-07
confidence: high
summary: "Practitioner guide for Boltz Client's autoswap feature — daemon-based automated Lightning channel rebalancing via submarine/reverse swaps. Covers the Liquid Rebalancing Triangle architecture, threshold configuration, budget controls, and operational modes for CLN/LND."
---

# Boltz Client Autoswap — Automated Channel Management

## Architecture: Liquid Rebalancing Triangle

The core channel management pattern uses three swap types in sequence:
1. **Reverse Swap** (LN → Liquid): Drains outbound capacity when channels are depleted
2. **Chain Swap** (Liquid → Bitcoin): Moves funds to mainchain when needed
3. **Submarine Swap** (Bitcoin → LN): Restores outbound capacity

Liquid is the intermediary layer because of dramatically lower fees (~19 sat miner fee vs 302+ for Bitcoin mainchain).

## Operational Modes

| Mode | Use Case | Swap Direction |
|------|----------|----------------|
| **Reverse** | Merchants receiving payments | LN → Liquid (restore inbound) |
| **Normal** | ATM operators, payment senders | Chain → LN (restore outbound) |
| **Dual** | Exchanges, routing nodes | Both directions |

## Configuration

### Threshold-Based Triggers
- **Single threshold**: Trigger swap when balance crosses one limit
- **Dual threshold**: Maintain balance between two limits, rebalance to midpoint
- **Per-channel**: Monitor individual channels independently
- **Node-wide (aggregate)**: Monitor total node balance

### Example Configuration (Merchant)
```toml
[autoswap]
enabled = true
type = "reverse"           # Drain outbound to restore inbound
threshold = 25             # Trigger at 25% inbound remaining
target = 75               # Rebalance to 75% inbound
budget = 50000            # Max 50k sats fees per period
budgetInterval = "7d"     # Rolling 7-day budget window
wallet = "liquid"         # Use Liquid for cost efficiency
```

### Budget Controls
- **Max fee per swap**: Percentage cap on individual swap fees
- **Rolling budget**: Total sats allocated to fees per time window
- **Failure backoff**: Exponential delay after failed swap attempts

## Deployment

### Requirements
- CLN or LND node (Linux amd64/arm64)
- Go 1.26.2+ and Rust toolchain for building
- Liquid wallet (built-in or external via Blockstream Green mnemonic import)

### Components
- `boltzd` — background daemon monitoring channels
- `boltzcli` — CLI for manual operations and configuration
- Interactive setup wizard for initial configuration

## Cost Analysis

### Liquid vs Mainchain Rebalancing
| Scenario (100k sats inbound) | Mainchain Cost | Liquid Cost | Savings |
|------------------------------|---------------|-------------|---------|
| Low fees (5 sat/vB) | ~2,500 sats | ~527 sats | 79% |
| Medium fees (50 sat/vB) | ~15,050 sats | ~527 sats | 96% |
| High fees (200 sat/vB) | ~60,000 sats | ~527 sats | 99% |

Liquid fees are consistently ~0.11 sat/vB due to underutilization and 1-minute block times.

### Fee Structure
- Percentage fee: 0.1% (Liquid) to 0.5% (TBTC)
- Miner fee: 19 sats (Liquid), 302+ sats (Bitcoin mainchain)
- Boltz covers Lightning routing fees (no pass-through)
- Zero-conf available on Liquid up to 1M sats

## Advanced Features

### Per-Channel vs Aggregate
- Per-channel: useful for routing nodes where specific channels need management
- Aggregate: simpler for merchants/payment receivers with uniform traffic

### Zero-Conf Swaps
- Enabled on Liquid for amounts ≤1M sats
- Eliminates 2-minute confirmation wait
- Not available on Bitcoin mainchain (mempoolfullrbf)

### BTCPay Plugin
- "Nodeless mode": Accept Lightning without running a node
- "Rebalance mode": Automated management for existing BTCPay nodes
- Functions as GUI wrapper around Boltz Client
- Currently open beta

## See Also
- Boltz swap lifecycle protocol mechanics
- Lightning channel capacity sizing (existing wiki article)
- LSP economics and fee models (existing wiki article)
