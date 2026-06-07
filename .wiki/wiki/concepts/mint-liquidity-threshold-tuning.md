---
title: "Mint Liquidity Threshold Tuning"
category: concept
sources:
  - raw/articles/2026-05-28-threshold-ecash-pol-calle.md
  - raw/repos/2026-05-28-threshold-hashpool-settlement-design.md
  - raw/articles/2026-05-28-threshold-ocean-dust-anchor.md
created: 2026-05-28
updated: 2026-05-28
tags: [mint-operations, threshold, ln-liquidity, rotation-cadence, ecash-pol, hashpool, ocean]
aliases: [ln_liquidity_threshold_sats, rotation threshold, mint tuning]
confidence: medium
volatility: warm
verified: 2026-05-28
summary: "Tuning ln_liquidity_threshold_sats. Anchors: Calle's ecash-pol monthly epochs with 1% LN float and rebalance-aligned-with-rotation; OCEAN's 2^20 sat dust threshold as an order-of-magnitude reference. Hashpool ties rotation to block events — a different model. Braiins's user-side threshold default is undocumented publicly."
---

# Mint Liquidity Threshold Tuning

> e# uses `ln_liquidity_threshold_sats` as the trigger for keyset rotation: when the mint's LN inbound liquidity crosses the threshold, it rotates. Setting this in sync with the upstream pool's push-payout threshold determines whether each pool payout cleanly triggers exactly one rotation, or rotations cluster, or payouts accumulate before rotating.

## What's actually documented

Honest framing: the intersection of "Braiins payout threshold" and "mint liquidity-rotation threshold" is **under-documented** as a specific operational topic. Each side has primary references; the pairing is original synthesis. The wiki should not invent numeric defaults; it should anchor to the references that exist and flag the rest as operator judgement.

## Calle's `ecash-pol` — the canonical cadence reference

The Cashu protocol author's [Ecash Proof of Liabilities](../../raw/articles/2026-05-28-threshold-ecash-pol-calle.md) gives concrete cadence principles, **not prescribed but reference**:

- **Monthly rotation epochs**, with the **last 24 epochs kept alive** — effectively a 24-month wallet redemption window.
- **~1% of total mint reserves held on Lightning** as an example LN float target; the rest on-chain in multisig.
- **Float rebalancing should happen at intervals similar to the rotation epoch length** — explicitly couples LN-swap cadence with rotation cadence. Reserve guardians deposit/withdraw monthly depending on float drift.

For e#, this maps as: `ln_liquidity_threshold_sats` should be sized so that crossing it happens **roughly monthly** at expected payout volume, *and* represents about 1% of the on-chain reserve target. Below threshold, payments accumulate; above, the keyset rotates and the float is rebalanced.

## OCEAN's dust anchor

[OCEAN's on-chain minimum is `1,048,576 sats` (exactly 2^20)](../../raw/articles/2026-05-28-threshold-ocean-dust-anchor.md). It carries forward when payouts fall below it — a dust-avoidance threshold representing the smallest payout that justifies on-chain settlement cost. e#'s default `ln_liquidity_threshold_sats = 1,000,000` is in the same order of magnitude — a useful framing for documenting *why* the default sits where it does, even though e#'s trigger is LN liquidity rather than on-chain.

## Hashpool's different model

[Hashpool ties rotation to block events](../../raw/repos/2026-05-28-threshold-hashpool-settlement-design.md), not LN liquidity. Tokens are burned into accumulating melt quotes as contributed (CREATED → ACCUMULATING → PAID on coinbase verification, or → FALLBACK → SETTLED via ecash). No numeric thresholds. The comparison is load-bearing: e#'s LN-trigger model is correct for an LN-payout-driven world (Braiins/OCEAN); a block-triggered fallback could complement it for solo mining mode. Hashpool's thresholds don't translate — its design space is different.

## What's NOT public

Things that would refine this further but aren't web-indexable:

- **Braiins's UI-side default / recommended push-trigger threshold** — academy.braiins.com pages truncated; "no minimum" copy is consistent but no published guidance on what miners typically pick (10k? 100k? 1M sats?). Worth confirming empirically (dashboard, Telegram).
- **HTLC fee economics at small payout sizes** — universally hand-waved as "no fee" across sources. The implicit channel-rebalance / inbound-liquidity cost that Braiins absorbs is nowhere quantified.
- **Operational consequences of mismatched thresholds** (Braiins push smaller than mint rotation threshold → accumulation; partial rotations) — no third-party source discusses this. The actual behavior is determined by e#'s own code in `crates/ehash-mint/src/keyset_lifecycle.rs` and `specs/keyset-lifecycle.md` — read those, don't guess.

## Practical recommendation for e#

1. **Keep `ln_liquidity_threshold_sats = 1,000,000` as the default** — it's in the OCEAN-dust order of magnitude and aligns with the "smallest payout worth a settlement event" intuition.
2. **Set the Braiins push threshold so each payout is ≤ the mint threshold**, so rotations don't get fragmented into partial states. Confirm via the Braiins UI what values are permissible.
3. **Re-check after observing actual payout cadence in production** — Calle's principle of "rebalance aligned with rotation" implies you want roughly one rotation per LN-rebalance cycle, not many.
4. **Document the chosen threshold in the operator runbook** alongside the on-chain reserve target — the two are linked by the 1% rule.

This is operator judgement, not a one-true-number. The wiki article cites principles; the per-deployment number is decided in the runbook.

## See Also

- [[bitcoin-lightning-mint-operations|Bitcoin/Lightning/Mint Operations]] ([Bitcoin/Lightning/Mint Operations](../concepts/bitcoin-lightning-mint-operations.md)) — keyset-rotation context
- [[mining-pool-ln-payout-flows|Mining-Pool LN Payout Flows]] ([Mining-Pool LN Payout Flows](../concepts/mining-pool-ln-payout-flows.md)) — Braiins push mechanics
- [[ldk-node-payment-event-glue|ldk-node Payment Event Glue]] ([ldk-node Payment Event Glue](../concepts/ldk-node-payment-event-glue.md)) — what triggers rotation
- [[stateful-data-backups-and-custody|Stateful Data, Backups & Key Custody]] ([Stateful Data, Backups & Key Custody](../concepts/stateful-data-backups-and-custody.md)) — keyset state is the persisted data
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [Ecash Proof of Liabilities (Calle)](../../raw/articles/2026-05-28-threshold-ecash-pol-calle.md) — monthly epochs, 1% LN float, rebalance-aligned-with-rotation
- [Hashpool SETTLEMENT_DESIGN](../../raw/repos/2026-05-28-threshold-hashpool-settlement-design.md) — block-triggered comparison
- [OCEAN dust anchor](../../raw/articles/2026-05-28-threshold-ocean-dust-anchor.md) — 1,048,576 sat order-of-magnitude reference
