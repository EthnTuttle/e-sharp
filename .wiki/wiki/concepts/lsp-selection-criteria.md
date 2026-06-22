---
title: "LSP Selection Criteria for ehash-mint"
type: concept
tags: [lsp, selection, evaluation, zeus, olympus, capacity, fees, reliability]
created: 2026-06-22
updated: 2026-06-22
confidence: high
sources:
  - raw/articles/2026-06-22-zeus-lsp-fee-schedule-channel-params.md
  - raw/articles/2026-06-22-spark-money-lsp-comparison-mobile-wallets.md
  - raw/articles/2026-06-22-spark-money-lightning-liquidity-marketplace.md
  - raw/articles/2026-06-22-lightning-channel-capacity-sizing-receive-heavy.md
  - raw/articles/2026-06-22-voltage-flow-shutdown-case-study.md
---

# LSP Selection Criteria for ehash-mint

A framework for evaluating LSPS-compliant Lightning Service Providers for the e# mint's inbound liquidity needs, plus a concrete assessment of available providers.

## Evaluation Framework

### Tier 1: Hard Requirements (must-have)

| Criterion | How to Verify |
|-----------|---------------|
| LSPS1 support | Connect → `lsps0.list_protocols` contains `1` |
| Peer reachable | Direct BOLT8 connection succeeds |
| Channel capacity ≥ 5M sats | `lsps1.get_info` → `max_initial_lsp_balance_sat` |
| Lease ≥ 4 weeks | `max_channel_expiry_blocks` ≥ 4032 |
| Private channels | Standard for all LSPS purchases |

### Tier 2: Economic Parameters (compare)

| Criterion | What to Compare |
|-----------|-----------------|
| Fee total | `fee_total_sat` for desired channel size (runtime query) |
| 0-conf support | `min_required_channel_confirmations = 0` → instant usability |
| Zero channel reserve | `supports_zero_channel_reserve = true` → full capacity usable |
| Payment flexibility | Lightning invoice vs on-chain options |
| Forwarding fees | On purchased channels (Zeus: zero) |

### Tier 3: Operational Quality (harder to measure)

| Criterion | Signal |
|-----------|--------|
| Node uptime | No standard metric — check Amboss/1ML for historical data |
| Network position | Channel count, capacity, betweenness centrality |
| Pricing stability | Spec says ≤ 1 change/day but no enforcement |
| Refund reliability | Spec requires resolution within 6 hours for failed orders |
| Shutdown risk | Revenue model diversity, team stability, community engagement |

### Tier 4: Protocol Completeness (bonus)

| Criterion | Value |
|-----------|-------|
| LSPS2 (JIT fallback) | Safety net when inbound exhausted |
| LSPS5 (webhooks) | Not needed for always-on mint |
| Lease extension API | Avoid channel close + re-purchase cycle |
| Aggregate capacity | Maximum total across all channels with this LSP |

## Provider Assessment (June 2026)

### Zeus/Olympus — RECOMMENDED

| Parameter | Value |
|-----------|-------|
| Protocols | LSPS1 + LSPS2 |
| Pubkey | `031b301307574bbe9b9ac7b79cbe1700e31e544513eae0b5d7497483083f99e581` |
| LSPS1 channel size | 100K - 10M sats |
| LSPS2 channel size | 100K - 5M sats |
| Lease range | 2 weeks - 12 months |
| JIT fee (< 1M) | 10,000 sats flat |
| JIT fee (1M-5M) | 1% |
| LSPS1 fee | Dynamic/quote-based (runtime query) |
| Aggregate cap | **10M sats total** (per-client) |
| Forwarding (purchased) | Zero |
| 0-conf | Yes (auto `trusted_peers_0conf`) |
| Uptime SLA | None published |
| Token required | No (optional) |
| Lease extensions | Yes (v0.10.0+) |
| Recovery | LDK seed-based (independent of LSP) |

**Strengths**: Only provider with both LSPS1+2, zero forwarding on purchased channels, instant 0-conf, well-documented, active development.

**Risks**: No published uptime SLA, operates with private channels (verification requires direct connection), single-vendor concentration.

### Blocktank (Synonym/Bitkit) — STATUS UNCERTAIN

| Parameter | Value |
|-----------|-------|
| Protocols | LSPS1 (no LSPS2) |
| Network position | "Top 100 out of 18,000+ nodes" (self-reported) |
| Uptime | "99%+ uptime" (only published reliability claim) |
| API docs | **403 Forbidden** (synonym.readme.io, June 2026) |
| Old server repo | Archived July 2024 |
| Website | Active (blocktank.to) but no technical details |

**Assessment**: API documentation is inaccessible. Old repo archived. Likely operational via Bitkit wallet but unclear if available to third-party LSPS1 clients. Would need to connect and call `get_info` to verify current parameters.

### C= (c-equals) — OFFLINE

| Parameter | Value |
|-----------|-------|
| Protocols | LSPS2 only (no LSPS1) |
| Website | **ECONNREFUSED** (cequals.xyz, June 2026) |

**Assessment**: Appears offline. Not viable.

## Capacity Sizing for the Mint

### Initial Purchase

- **Minimum channel**: 3M sats (below this, reserves consume too much)
- **Recommended**: 5-10M sats per channel for multiple payouts before rebalancing
- **Number of channels**: 2-3 for redundancy and MPP support

### Depletion Math

At 200K sat average OCEAN payout:
- 5M channel → depletes in ~25 payouts (~25 days at 1/day, ~4 days at 6/day)
- 10M channel → ~50 payouts before rebalancing needed

### Rebalancing Trigger

Rebalance when inbound < 2x largest expected payment (< 1M sats if max payout is 500K).

### Lifecycle

1. **Bootstrap**: Purchase 5-10M from Olympus via LSPS1 (instant, 0-conf)
2. **Diversify**: Open second channel with well-connected routing node (Magma or manual)
3. **Steady state**: Monitor capacity, splice-in or submarine swap when depleted
4. **Lease renewal**: Extend before expiry (Olympus supports this in v0.10.0+)

## Multi-LSP Strategy

No wallet or mint has shipped multi-LSP failover in production. For e#:

1. **Primary**: Olympus LSPS1 channel (instant, 0-conf, zero forwarding)
2. **Backup**: Manual channel with a top-100 routing node (Magma/direct)
3. **Future**: Liquidity Ads (BOLT #878) when LDK supports it; Splicing when cdk-ldk-node exposes it

This ensures one LSP shutdown doesn't halt all Lightning receiving.

## Alternatives to Dedicated LSPs

| Approach | Cost | Trust | LDK Support | Viability |
|----------|------|-------|-------------|-----------|
| LSPS1 (Olympus) | Quote-based | Trust LSP | Production | Now |
| Magma P2P | 2.6-4% APR | Trust peer | Any impl | Now |
| Lightning Pool | Auction-based | Platform | LND only | No |
| Liquidity Ads | Market (zero platform fee) | Trustless (CSV) | Not yet | Future |
| Self-open + splice | Mining fee only | Self-sovereign | Experimental | Medium-term |

**Recommended path**: LSPS1 (Olympus) for bootstrap → self-managed channels + splicing as volume stabilizes.

## Risk Matrix

| Risk | Probability | Impact | Mitigation |
|------|-------------|--------|------------|
| Olympus shutdown | Low-medium | High (sole LSPS1 provider) | Backup channel with routing node |
| Channel force-close | Low | Medium (1-14 day timelock) | Multiple channels, LDK seed backup |
| Fee spike during purchase | Medium | Low (fee known before commit) | Reject and wait for lower fees |
| 10M aggregate cap hit | Low (for single mint) | Medium | Monitor; request cap increase |
| Lease expiry without renewal | Low | Low (LSP MAY close, often doesn't) | Auto-renew before expiry |
| Privacy (LSP sees all payments) | Certain | Accepted | Mint is already a visible server |

## Programmatic Evaluation

The LSPS1 spec requires LSPs to expose all parameters via `get_info`. Implementation:

```rust
// Connect to LSP, query capabilities
let info = node.lsps1_liquidity().get_info();
// Evaluate against requirements:
assert!(info.max_initial_lsp_balance_sat >= 5_000_000);
assert!(info.max_channel_expiry_blocks >= 4032);
assert!(info.supports_zero_conf);
```

This enables runtime LSP comparison if more LSPS1 providers emerge.

## See Also

- [[ldk-node-lsps-integration]] — The ~50-line integration to expose LSPS in cdk-ldk-node
- [[lsps-protocol-stack]] — Full protocol specification details
- [[lsp-economics-and-fee-models]] — Broader fee analysis and sustainability
- [[lsp-trust-privacy-tradeoffs]] — Trust model and censorship risks
- [[ldk-splicing-status]] — Medium-term alternative to repeated LSP purchases
- [[lsp-landscape-and-market]] — Market evolution and consolidation trends
