---
title: "LSP Economics: Fee Models, Capital Requirements, and Business Sustainability"
source: https://acinq.co/blog/phoenix-splicing-update
type: article
tags: [lsp, economics, fees, capital, business-model, sustainability]
date: 2026-06-21
confidence: medium
summary: "Comparative analysis of LSP fee structures (Phoenix, Zeus, LSPS2 generic), capital economics, the sustainability question (Voltage/Mutiny shutdowns), and the two dominant pricing models."
---

# LSP Economics

## Fee Models Comparison

### Phoenix (ACINQ) — Splicing Model

| Operation | Fee |
|-----------|-----|
| Sending via Lightning | 0.4% flat |
| Receiving via Lightning | Free |
| Sending on-chain | Mining fees only |
| Receiving on-chain / insufficient liquidity | Mining fees + 1,000 sat one-time |

Key insight: Splicing moved Phoenix from per-channel pricing to per-operation pricing. "Adding or removing funds to the channel doesn't add future risk and can be priced at current cost."

Previous (2nd-gen): 0.05%-0.5% variable sending, 1% + 3,000 sat minimum receiving. Under optimal 3rd-gen conditions, deposit costs dropped to under 500 sat.

### Zeus/Olympus — Tiered Model

| Operation | Fee |
|-----------|-----|
| JIT channel (0-conf) up to 1M sats | 10,000 sats flat |
| JIT channel (0-conf) 1M-5M sats | 1% proportional |
| Wrapped invoices without channel open | 2 sats |
| Forwarding on purchased channels | Zero fee |
| LSPS1 advance purchase | Competitive pricing (quote-based) |
| ZEUS Pay | Zero |

Fees vary in high-fee environments based on block space demand.

### LSPS2 Generic Formula

```
opening_fee = max(min_fee_msat, (payment_size_msat * proportional + 999999) / 1000000)
```

- Uses PPM (parts-per-million) proportional rate + minimum fee floor
- "Minimum fee is used instead of an additive base fee as this mimics similar financial services"
- Fee deducted directly from received payment
- Must be strictly less than payment_size_msat
- Fee menus have strictly monotonic increases (transparency requirement)

### LSPS1 Channel Purchase

- `fee_total_sat`: Total fee for channel opening
- `order_total_sat = fee_total_sat + client_balance_sat`
- Lease duration via `channel_expiry_blocks`
- Refund on overpayment: `order_total_sat - (transaction_size × onchain_fee_rate)`

## Two Dominant Pricing Models

1. **Fixed fee + proportional tiers** (Zeus): Simple, predictable for users. 10,000 sat or 1% based on amount.
2. **Pure proportional with floor** (LSPS2/Phoenix): Scales with payment size, minimum ensures profitability on small amounts.

## Capital Economics

### The Core Challenge

LSPs must lock BTC in channels for extended periods (`channel_expiry_blocks` / `min_lifetime`). The opportunity cost of capital dominates the business model.

### Capital Requirements

- Meaningful LSP operation likely requires millions of dollars in BTC locked in channels
- Each channel represents locked capital that cannot be used elsewhere
- Channel utilization rates are typically low (many channels sit idle for days/weeks)
- Rebalancing costs add overhead (circular routing, submarine swaps, splicing)

### On-Chain Fee Exposure

LSPs bear significant risk from fee environment volatility:
- Channel opens cost unpredictable amounts (vbyte rates fluctuate 5x-50x)
- Zeus explicitly: fees "vary based on block space demand"
- Phoenix's splicing solution: reprice at "current cost" per-operation rather than amortizing over uncertain lifetime
- High-fee periods can make JIT channels uneconomical for small payments entirely

### Revenue Streams

Routing revenue alone is insufficient:
- Lopp's data: 17,025 sats earned in 6 months of expert operation (vs. 31,897 sats in on-chain fees)
- "You will not make money routing unless you have serious liquidity"
- LSPs need supplemental revenue: SDK licensing, enterprise services, wallet fees, custodial products

## Business Sustainability Evidence

### Shutdowns (Evidence of Unsustainability)

- **Voltage Flow 2.0** (September 2024): "Static provisioning didn't serve seamless merchant experiences, liquidity lock-up issues, added application complexity for developers"
- **Mutiny Wallet** (December 31, 2024): Running their own LSP with LDK proved uneconomical under 2024 conditions. Pivoted to unrelated products (OpenSecret, Maple AI).

### Survivors' Revenue Models

| Provider | Primary Revenue | LSP as... |
|----------|----------------|-----------|
| ACINQ | phoenixd enterprise, 0.4% routing | Core product |
| Breez | SDK licensing (75+ integrators) | Platform feature |
| Zeus | Wallet features + LSP fees | Direct revenue |
| Lightspark | Enterprise SaaS (Grid) | Infrastructure |

### Key Insight

Only providers with **alternative revenue streams** or **protocol-level cost reductions** (splicing, Liquid swaps) appear sustainable long-term. Pure "LSP as a business" models have failed.

## Implications for e# Project

For a mining pool mint receiving Lightning payments:
- **As LSP consumer**: Cost of receiving via LSP (JIT or pre-purchase) must be weighed against payment size. Pool payouts are typically 50K-500K sats — well within economical JIT channel territory (10K sat fee on 500K = 2%).
- **Inbound liquidity**: The mint needs inbound liquidity to receive from pools. Options: LSPS1 pre-purchase, or liquidity ads + splicing if using Eclair/Phoenix-style architecture.
- **Running own LSP**: Unlikely to be economical unless serving many miners with channels. The lightning-liquidity crate's service-side is available but capital requirements are significant.
