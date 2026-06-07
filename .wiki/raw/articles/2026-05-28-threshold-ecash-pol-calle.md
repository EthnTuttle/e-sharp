---
title: "Ecash Proof of Liabilities — Cashu mint rotation & LN float sizing (Calle)"
source: "https://gist.github.com/callebtc/ed5228d1d8cbaade0104db5d1cf63939"
type: articles
ingested: 2026-05-28
tags: [cashu, ecash-pol, mint-operations, rotation-cadence, ln-float, calle, threshold]
summary: "Calle's canonical reference: monthly rotation epochs with the last 24 kept alive (24-month wallet redemption window); ~1% of mint reserves held on Lightning; float rebalancing aligned with rotation cadence. Author explicitly: timing is operator's choice."
credibility: high
---

# Ecash Proof of Liabilities (Calle)

Path: **threshold**. Primary reference, by the Cashu protocol author, directly addressing rotation cadence and LN float sizing.

## Key findings

- **Reference rotation cadence**: **monthly epochs**, with the **last 24 epochs kept alive** (effectively a 24-month wallet redemption window).
- **LN float sizing**: **~1% of total mint reserves** held on Lightning as an example target, with majority on-chain in multisig.
- **Float rebalancing should happen at intervals similar to the rotation epoch length** — explicitly couples LN-swap cadence with rotation cadence.
- Reserve guardians deposit/withdraw monthly depending on whether the float drifts above/below the target percentage.
- Author explicitly states timing/intervals are **not prescribed** — operators choose.

## Relevance to e#

Anchors the "how often should the mint rotate" question in established Cashu practice (monthly). The 1% LN float rule + the rebalance-aligns-with-rotation principle directly informs how to size `ln_liquidity_threshold_sats` relative to expected mint volume: it should be ~1% of the target on-chain reserves *and* aligned with how often Braiins is pushing payouts (so rotations and inflows interleave cleanly).
