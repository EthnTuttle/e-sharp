---
title: "OCEAN Lightning Payouts — BOLT12-only (official docs)"
source: "https://ocean.xyz/docs/lightning"
type: articles
ingested: 2026-05-28
tags: [ocean, mining-pool, bolt12, payouts, bip-322, lightning, non-custodial]
summary: "OCEAN pays out via BOLT12 offers exclusively — not BOLT11, not LNURL, not Lightning Address. Requires a signed message (BIP-322 or legacy) binding an OCEAN-registered Bitcoin address to the BOLT12 offer."
credibility: high
---

# OCEAN Lightning Payouts — BOLT12-only

Primary pool docs. Definitive source for the BOLT12 path.

## Key findings

- **BOLT12 offers exclusively** — explicitly not BOLT11, not LNURL, not Lightning Address.
- Miners must **sign a message** (BIP-322 or legacy) with the private key of their OCEAN-registered Bitcoin address, binding it to a BOLT12 offer.
- Lightning payout is attempted **every block**; on failure, on-chain fallback triggers when accrued earnings reach 0.01048576 BTC (≈ 2^20 sat).
- Requires a BOLT12-capable wallet (Core Lightning, Eclair, LDK-based, Lexe, Coinos). Alby Hub ≥1.21.2 currently breaks BOLT12 decoding.
- **Non-custodial**: paid directly from coinbase via the Lightning offer (no pool custody between payouts).

## Relevance to e#

For OCEAN as an upstream pool, e# **must** provide its BOLT12 offer (already implemented via `cdk-ldk-node`) plus a Bitcoin address it can sign with (BIP-322). Critically, **OCEAN does not accept Lightning Address** — so the LNURL work being added does not unlock OCEAN payments; it covers Braiins-class payers. The signed-message binding pattern is directly relevant to how e# would register its mint with OCEAN.
