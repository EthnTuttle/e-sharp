---
title: "Lightning Service Providers"
type: topic
tags: [lsp, lightning, liquidity, channels, jit, lsps]
created: 2026-06-21
updated: 2026-06-21
confidence: high
sources:
  - raw/articles/2026-06-21-lsps-specification-family.md
  - raw/articles/2026-06-21-lightning-liquidity-crate.md
  - raw/articles/2026-06-21-phoenix-splicing-lsp-architecture.md
  - raw/articles/2026-06-21-lsp-criticisms-trust-privacy.md
  - raw/articles/2026-06-21-lsp-landscape-evolution.md
  - raw/articles/2026-06-21-liquidity-ads-bolt-878.md
  - raw/articles/2026-06-21-lsp-economics-fee-models.md
  - raw/articles/2026-06-21-zero-conf-channels-jit-mechanics.md
---

# Lightning Service Providers

A Lightning Service Provider (LSP) is a node that manages channel liquidity on behalf of wallet users — opening channels, provisioning inbound capacity, and handling the operational complexity of Lightning Network participation. LSPs enable non-technical users to send and receive Lightning payments without managing channels, routing, or on-chain transactions.

## Why LSPs Exist

Lightning requires inbound channel capacity to receive payments. Without an LSP, a new user must:
1. Acquire on-chain Bitcoin
2. Open a channel (wait for confirmations)
3. Somehow convince someone to open a channel back (for inbound capacity)
4. Manage rebalancing as channels drain

This is operationally impossible for mobile users. LSPs solve it by opening channels on behalf of users, either pre-paid (LSPS1) or triggered by incoming payments (LSPS2 JIT channels).

## How It Works (LSPS2 JIT Flow)

The dominant onboarding mechanism:

1. User's wallet connects to LSP via BOLT8, negotiates JIT channel terms
2. Wallet receives a "fake SCID" from LSP to embed in invoices as route hint
3. When a payer sends payment, it routes through the LSP toward the fake SCID
4. LSP intercepts the HTLC, opens a zero-conf channel to the user's wallet
5. LSP forwards the payment minus an opening fee (deducted from the received amount)
6. User now has a real Lightning channel and received their first payment

After this, the channel works normally for all subsequent payments.

## Protocol Standard: LSPS

Four finalized specifications (bLIPs, December 2024):

| Spec | bLIP | Purpose |
|------|------|---------|
| LSPS0 | 50 | Transport (JSON-RPC 2.0 over BOLT8 msg 37913) |
| LSPS1 | 51 | Channel Purchase (pre-paid inbound liquidity) |
| LSPS2 | 52 | JIT Channels (receive-triggered channel opening) |
| LSPS5 | 55 | Webhooks (mobile push notifications for offline clients) |

Discovery: LSPs advertise via feature bit 729 (`option_supports_lsps`) in gossip.

Reference implementation: `lightning-liquidity` crate in rust-lightning (client: production, service: beta).

## Market Landscape (2026)

Five competing approaches have emerged:

| Approach | Provider | Key Mechanism |
|----------|----------|---------------|
| Splicing-based | ACINQ/Phoenix | Single dynamic channel, BLIP36 on-the-fly funding |
| Swap-based | Breez SDK Liquid | Lightning ↔ Liquid submarine swaps |
| LSPS standard | Zeus/Olympus, LDK | JIT channels + advance purchase via bLIPs |
| Enterprise managed | Lightspark Grid | Full-service infrastructure + UMA |
| New L2 | Spark (Breez) | Bypass Lightning liquidity constraints entirely |

Notable shutdowns: Voltage Flow 2.0 (Sept 2024), Mutiny Wallet (Dec 2024) — both due to unsustainable economics.

## Economics

| Provider | JIT Channel Fee | Send Fee |
|----------|----------------|----------|
| Phoenix | Mining fee + 1,000 sat | 0.4% |
| Zeus | 10K sat (<1M) / 1% (1M-5M) | 0 on purchased channels |
| LSPS2 | max(min_fee, ppm × amount) | Per LSP policy |

**Sustainability challenge**: Capital lockup (millions in BTC), low routing revenue, on-chain fee exposure. Only providers with alternative revenue survive (SDK licensing, enterprise, wallet fees).

## Trade-offs

| Benefit | Cost |
|---------|------|
| Instant onboarding | Privacy (LSP sees all payments) |
| No channel management | Single point of failure |
| Mobile-friendly | Practical centralization |
| Non-custodial | Operational trust required |

## Future Direction

- **Liquidity ads** (BOLT #878): Decentralized provision via gossip — any node can be a provider
- **Splicing**: Dynamic channel resizing eliminates multi-channel complexity
- **Channel factories**: Could reduce on-chain costs 90%+ (requires covenants)
- Protocol-level solutions may eventually make dedicated LSPs optional for established users, but new user onboarding will always require some form of assisted channel opening

## Concept Articles

- [[lsps-protocol-stack]] — Full specification details
- [[zero-conf-jit-channel-mechanics]] — How JIT channels work technically
- [[lsp-economics-and-fee-models]] — Fee structures and sustainability
- [[lsp-landscape-and-market]] — History, evolution, consolidation
- [[lsp-trust-privacy-tradeoffs]] — Criticisms and mitigations
- [[ldk-node-lsps-integration]] — How to integrate LSPS with cdk-ldk-node (~50 line gap)
- [[lsp-selection-criteria]] — Evaluation framework, provider assessment, capacity sizing
- [[ldk-splicing-status]] — LDK splicing: shipped v0.2, experimental, v0.3 hardening
- [[channel-factories-and-scaling]] — Spillman channels, SuperScalar, Ark, CTV timeout trees

## Relevance to e#

The e# mint uses `cdk-ldk-node` which depends on LDK Node → `lightning-liquidity`. Potential applications:
- **Consuming LSP services (LSPS1)**: Pre-purchase inbound liquidity for receiving pool payouts. ~50 lines to expose in cdk-ldk-node. **Recommended approach.**
- **Splicing**: Available in LDK v0.2 for dynamic channel resizing, but experimental and not yet exposed by cdk-ldk-node.
- **Running as LSP**: Provision channels to miners (capital-intensive, likely impractical)
- **Future (SuperScalar)**: If implemented, a factory-based LSP could onboard many miners from a single UTXO. Spillman-style one-way channels relevant for payout flows (LSP → miner).
