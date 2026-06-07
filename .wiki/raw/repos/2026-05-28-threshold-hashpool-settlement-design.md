---
title: "Hashpool SETTLEMENT_DESIGN.md — block-event-triggered rotation"
source: "https://github.com/vnprc/hashpool/blob/master/docs/SETTLEMENT_DESIGN.md"
type: repos
ingested: 2026-05-28
tags: [hashpool, settlement, block-trigger, rotation, melt-quotes, comparison]
summary: "Hashpool (sibling project to e#) triggers rotation on block events, not LN liquidity. Uses accumulating melt quotes: tokens burned into quotes as contributed. No numeric defaults for thresholds — explicitly operator-configurable."
credibility: medium
---

# Hashpool SETTLEMENT_DESIGN.md

Path: **threshold**. Sibling-project comparison — different rotation trigger model.

## Key findings

- Hashpool's rotation trigger is **"when the pool finds a block"** — fundamentally different from e#'s LN-liquidity-threshold trigger.
- Uses **accumulating melt quotes**: tokens are burned into quotes as contributed (eliminates double-spend by construction).
- State machine: `CREATED → ACCUMULATING → PAID` (on-chain coinbase verification) or `ACCUMULATING → FALLBACK → SETTLED` (ecash fallback).
- **No numeric defaults** specified for LN liquidity thresholds, payout cadence, or melt windows — explicitly "configurable by the mint."
- Notes that the coinbase scriptSig 100-byte hard limit constrains on-chain payout per-block.

## Relevance to e#

Direct comparison point — hashpool ties rotation to block events, e# ties it to LN liquidity. The contrast is load-bearing: e#'s design is correct for an LN-payout-driven world (Braiins/OCEAN), and a block-triggered fallback could complement it for solo-mining mode. No threshold numbers to borrow from hashpool — its design space is different.
