---
title: "Zeus/Olympus LSP Fee Schedule and Channel Parameters"
source: https://docs.zeusln.app/lsp/fees
type: article
tags: [zeus, olympus, lsp, fees, lsps1, lsps2, channel-parameters]
date: 2026-06-22
confidence: high
summary: "Official Zeus/Olympus LSP documentation: fee schedule (10K flat <1M, 1% 1-5M JIT), channel sizes (100K-10M LSPS1, 100K-5M JIT), lease durations (2 weeks - 12 months), 10M aggregate cap, zero forwarding on purchased channels."
---

# Zeus/Olympus LSP Fee Schedule and Channel Parameters

Primary documentation from docs.zeusln.app covering fees, channel differences, and operational parameters.

## Fee Schedule

### JIT Channel Opens (LSPS2)
- Up to 1M sats: flat 10,000 sats
- 1M - 5M sats: 1% of channel size
- Fees may vary in high on-chain fee environments

### Wrapped Invoices (no channel open)
- 2 sats

### Forwarding (on purchased channels)
- Zero fee forwarding on purchased 0-conf channels

### ZEUS Pay
- Zero fees

### LSPS1 (Purchase in Advance)
- "Competitively priced" — exact formula not published
- Quotes available via channels.zeuslsp.com portal
- Fee known before commitment per LSPS1 spec (`fee_total_sat`)

## Channel Size Limits

| Type | Minimum | Maximum |
|------|---------|---------|
| On-chain funded | 150,000 sats | 1,500,000 sats |
| JIT (LSPS2) | 100,000 sats | 5,000,000 sats |
| Purchase in advance (LSPS1) | 100,000 sats | 10,000,000 sats |

## Aggregate Capacity Cap

**10,000,000 sats total** across all channels with Olympus. This is per-client.

## Lease Durations (LSPS1)

- Minimum: 2 weeks
- Maximum: 12 months
- User-selected at purchase time
- Lease extensions available via Zeus app (v0.10.0+)

## Channel Characteristics

### On-chain funded channels
- Routing fees: 5000 ppm + 1 sat base
- Higher closure risk if balance favors LSP side
- Standard confirmations required

### JIT channels (LSPS2)
- 3-month minimum lease
- Reduced routing fees vs on-chain-funded
- Zero-conf (immediate usability)
- Private channels only

### Purchased channels (LSPS1)
- Zero forwarding fees on 0-conf purchased channels
- Private by default
- Configurable lease duration

## Node Identity

- Pubkey: `031b301307574bbe9b9ac7b79cbe1700e31e544513eae0b5d7497483083f99e581`
- Operates with private channels (not visible in public gossip)
- Connectivity verification requires direct BOLT8 connection

## Operational Notes

- No published SLA or uptime guarantee
- No published API rate limits
- LSPS1 pricing is dynamic/quote-based (requires runtime query)
- Token authentication optional (not required)
- Supports both Lightning and on-chain payment for purchases
