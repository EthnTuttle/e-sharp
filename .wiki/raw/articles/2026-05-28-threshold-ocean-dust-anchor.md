---
title: "OCEAN payout review — 0.01048576 BTC dust anchor & BOLT12 framing"
source: "https://d-central.tech/ocean-mining-pool-guide/"
type: articles
ingested: 2026-05-28
tags: [ocean, threshold, dust-anchor, bolt12, datum, non-custodial]
summary: "OCEAN's on-chain minimum is 0.01048576 BTC = 1,048,576 sats (2^20) — the dust anchor that informs the e# default ln_liquidity_threshold_sats=1,000,000. Lightning via BOLT12 is threshold-free. Non-custodial: direct from coinbase."
credibility: medium
---

# OCEAN payout review — 0.01048576 BTC dust anchor

Path: **threshold**. Anchors the order-of-magnitude reasoning for e#'s default threshold.

## Key findings

- **OCEAN on-chain minimum: 0.01048576 BTC = 1,048,576 sats (exactly 2^20)** — confirms the reference point.
- Rationale: rewards under threshold **carry forward** to next block — dust avoidance, not user-configurable.
- **Lightning via BOLT12 is threshold-free** — eliminates accumulation entirely.
- **Non-custodial**: payouts come **directly from coinbase**, never touch OCEAN's wallet — different from Braiins's custodial-then-LN-push model.
- Fees: 2% standard, 1% with DATUM gateway (running a full node).

## Relevance to e#

e#'s default `ln_liquidity_threshold_sats = 1,000,000` (≈ 1M sats) is in the same order of magnitude as OCEAN's 1,048,576-sat on-chain dust threshold. That's the "smallest payout size that justifies on-chain settlement cost" framing — a useful intuition for documenting why the default sits where it does, even though e#'s trigger is LN liquidity (not on-chain).
