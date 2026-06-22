---
title: "Lightning Channel Capacity Sizing for Receive-Heavy Nodes"
source: https://darthcoin.substack.com/p/managing-lightning-node-liquidity
type: article
tags: [capacity, sizing, inbound, receive-heavy, rebalancing, channel-management]
date: 2026-06-22
confidence: medium
summary: "Practitioner guide for sizing inbound capacity: 3M sat minimum useful channel, 5-10M recommended for receive-heavy, 2-3 channels for redundancy/MPP, depletion math for mining payouts, rebalancing strategies (submarine swaps, splice, fee adjustment)."
---

# Lightning Channel Capacity Sizing for Receive-Heavy Nodes

Combined practitioner guidance on sizing inbound liquidity for nodes that primarily receive payments (merchants, mints, payout destinations).

## Minimum Channel Size

- **3M sats minimum** for a useful public routing channel (smaller channels have reserves eating too much capacity)
- Channel reserve (typically 1% each side) means a 1M channel only has ~980K usable
- For private channels (like LSP-opened): reserve may be zero if LSP supports `zero_channel_reserve`

## Recommended Sizing for a Mining Payout Mint

Given 50K-500K sat payouts:
- **5-10M sats per channel** to handle multiple payouts before needing rebalancing
- **2-3 channels minimum** for:
  - Multi-part payment (MPP) support (payments split across channels)
  - Redundancy (one channel offline doesn't stop all receiving)
  - Load distribution

## Depletion Math

For OCEAN per-block payouts (assume 200K sat average):
- A 5M sat inbound channel depletes in ~25 payouts
- At ~1 payout/day (small miner): ~25 days before rebalancing needed
- At ~6 payouts/day (larger operation): ~4 days before rebalancing

For Braiins threshold payouts:
- Configurable threshold (minimum ~100 sats)
- Less frequent, larger lump sums
- More predictable depletion timing

## Rebalancing Trigger

Rebalance when inbound capacity drops below **2x the largest expected payment**:
- If max expected payment is 500K sats → rebalance at 1M remaining inbound
- This provides buffer for timing and multi-part payments

## Rebalancing Methods

| Method | Cost | Speed | Trust |
|--------|------|-------|-------|
| Submarine swap out (Boltz/Deezy) | ~0.5-1% | Minutes | Swap service |
| Loop Out (Lightning Labs) | ~0.5% | Minutes | Lightning Labs |
| Splice-out | Mining fee only | 1 confirmation | Self-sovereign |
| New LSPS1 purchase | LSP fee | Instant (0-conf) | LSP |
| Fee adjustment (lower inbound fee) | Free | Slow (organic) | None |

## Operational Cost Benchmarks

- Submarine swap: ~1000 sats per 500K (~0.2%)
- LSPS1 new channel: quote-based (Zeus doesn't publish LSPS1 fees)
- JIT (if fallback): 10K flat or 1% (Zeus rates)
- Splice: ~500 sats mining fee under optimal conditions (Phoenix data)

## Capacity Management Strategy for the Mint

### Phase 1: Bootstrap (Day 1)
- Purchase 5-10M sat channel from LSP via LSPS1
- Single channel is acceptable initially

### Phase 2: Diversify (Week 2-4)
- Open second channel with a well-connected routing node (manually or via Magma)
- Total: ~10-20M inbound across 2 channels

### Phase 3: Steady State
- Monitor inbound capacity (automated check every 10 minutes)
- When below threshold: splice-in if supported, else submarine swap
- Re-purchase from LSP only if existing channels depleted beyond recovery

### LSPS1 Lease Lifecycle
- Maximum lease (Zeus): 12 months
- After expiry: LSP "MAY" close (permissive, not forced)
- Best practice: renew lease before expiry or have backup channels ready
- If lease expires and LSP doesn't close: channel continues working normally

## Phoenix Splice-Based Model (Future Direction)

- Single dynamic channel resized via splicing
- Splice-in automatically increases capacity when receiving
- Fee: mining fees only (~500 sats optimal)
- Zero-conf swap-in-potentiam for instant receive
- Goal: 1 UTXO per user (optimal for self-custody)
- Currently Phoenix-specific; LDK splicing experimental
