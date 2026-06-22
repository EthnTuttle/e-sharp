---
title: "Spark.money LSP Comparison and Mobile Wallet Architecture Analysis"
source: https://www.spark.money/research/lightning-service-providers-explained
type: article
tags: [lsp, comparison, mobile-wallets, multi-lsp, failover, reliability]
date: 2026-06-22
confidence: high
summary: "Combined analysis from Spark.money: LSP market status (Olympus only active LSPS1), multi-LSP failover unimplemented everywhere, Phoenix/Zeus/Breez wallet architectures and LSP dependencies, wallet recovery paths."
---

# Spark.money LSP Comparison and Mobile Wallet Architecture

Combined findings from Spark.money research articles on LSP landscape, mobile wallet implementations, and provider comparison.

## Active LSPs (2026)

| Provider | Protocol | Status |
|----------|----------|--------|
| ACINQ/phoenixd | Proprietary (splicing + BLIP36) | Active |
| Olympus (Zeus) | LSPS1 + LSPS2 | Active |
| Lightspark | Managed enterprise | Active |
| Breez SDK | Liquid submarine swaps + Spark | Active |
| LDK | LSPS2 (library, not service) | Active |

## Deprecated/Shutdown

| Provider | Shutdown Date | Reason |
|----------|--------------|--------|
| Voltage Flow 2.0 | Sept 2024 | Liquidity lock-up, complexity |
| Mutiny Wallet | Dec 2024 | LSP economics untenable |
| Breez Greenlight | Deprecated | Replaced by Liquid SDK |

## Key Finding: Olympus is the Only Active LSPS1 Provider

ACINQ uses proprietary dual-funding/splicing (NOT LSPS specs). Blocktank API docs now return 403. C= (c-equals) website returns ECONNREFUSED. This makes Olympus the de facto sole LSPS1 option.

## Multi-LSP Failover: Unimplemented Everywhere

- No wallet currently implements multi-LSP failover in production
- LSPS specification aims to enable switching without code changes, but no one has shipped it
- Switching providers requires on-chain operations (expensive, slow)
- "Multi-LSP architectures are technically possible but add complexity in channel management and balance distribution"

## Wallet-Specific LSP Dependencies

### Phoenix (ACINQ)
- Complete dependency on ACINQ as sole LSP
- If ACINQ unavailable → force-close + timelock wait
- Recovery: ACINQ-managed encrypted SCB storage (depends on LSP being alive)
- Protocol: Proprietary dual-funding + splicing (not LSPS)

### Zeus (Olympus)
- LDK-based node with 12-word seed recovery (more self-sovereign)
- LSPS1 + LSPS2 support
- Recovery independent of LSP (seed-based)
- Lease extension via app (v0.10.0+)

### Breez Nodeless
- Eliminates LSP dependency entirely via Liquid submarine swaps
- Different trust model (Liquid federation)
- No channel management needed

## Trust Model

- LSPs are "not custodians" but trust is "operational (availability, routing, pricing) rather than custodial"
- "If that LSP goes down, the user loses Lightning connectivity until they force-close channels and re-establish connections elsewhere"
- Capital efficiency is "the primary constraint on LSP scalability"

## Recovery Paths

| Wallet | Recovery Method | LSP Dependency |
|--------|----------------|----------------|
| Phoenix | ACINQ-encrypted SCB | Yes (ACINQ must be alive) |
| Zeus | 12-word seed + force-close | No (self-sovereign) |
| Breez | Liquid keys | No (federation model) |
| LDK Node | SCB + seed + peer-initiated force-close | Peer must be alive OR wait for timelock |

## No Public LSP Monitoring Exists

- No dashboards, no historical uptime data, no SLAs
- Amboss tracks node-level metrics but has no LSP-specific framework
- Blocktank claims "99%+ uptime" — only LSP with any published reliability claim
- Community ratings (Zeus GitHub discussions) are subjective: Olympus rated 10/10, Megalithic 9/10
