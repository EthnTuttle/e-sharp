---
title: "Mining-Pool Lightning Payout Flows (OCEAN, Braiins)"
category: concept
sources:
  - raw/articles/2026-05-28-ocean-bolt12-payouts.md
  - raw/articles/2026-05-28-braiins-pool-lightning-address-payouts.md
  - raw/articles/2026-05-28-lud-03-lnurl-withdraw-spec.md
created: 2026-05-28
updated: 2026-05-28
tags: [mining-pool, ocean, braiins, lightning, payouts, bip-322, threshold, voltage]
aliases: [pool payouts, ocean payouts, braiins payouts]
confidence: high
volatility: warm
verified: 2026-05-28
summary: "How upstream mining pools actually push Lightning payouts. OCEAN: every block, BOLT12 offer + BIP-322 signed address, on-chain fallback at ~0.01 BTC. Braiins: threshold trigger, Lightning Address, via Voltage. No major pool supports LNURL-withdraw — it doesn't fit pool→sub-pool."
---

# Mining-Pool Lightning Payout Flows

> Knowing exactly *how* upstream pools push payments shapes what the e# mint must expose. The two pools that pay over Lightning today (OCEAN and Braiins) have fundamentally different mechanics — protocol choice, trigger, fallback, identity binding. Anything else is on-chain.

## OCEAN: BOLT12 every block, BIP-322 binding, on-chain fallback

- **Protocol**: BOLT12 offers exclusively — explicitly **not** BOLT11, **not** LNURL, **not** Lightning Address.
- **Identity binding**: the miner (= e# mint here) must **sign a message** (BIP-322 or legacy) with the private key of an OCEAN-registered Bitcoin address, binding it to a BOLT12 offer. This is the non-custodial guarantee: payouts go from the coinbase to the offer.
- **Trigger**: Lightning payout is attempted **every block**.
- **Fallback**: on Lightning failure, on-chain triggers when accrued earnings reach `0.01048576 BTC` (≈ 2^20 sat).
- **Wallet compatibility on the receiver side**: needs a BOLT12-capable wallet (CLN, Eclair, LDK-based, Lexe, Coinos). Alby Hub ≥1.21.2 currently breaks BOLT12 decoding.
- **Non-custodial**: paid directly from coinbase via the Lightning offer; no pool custody between payouts.

For e#, this means a working OCEAN integration requires (a) the existing `cdk-ldk-node` reusable BOLT12 offer, and (b) a Bitcoin address the mint can produce a BIP-322 signature for. The signed-message registration is the non-trivial integration step beyond just having the offer.

## Braiins: threshold trigger, Lightning Address, via Voltage

- **Protocol**: a **Lightning Address** (e.g. `[email protected]`), configured in the pool dashboard under "Bitcoin Account (BTC) → Lightning Payout."
- **Trigger**: configurable threshold (in sats) — push-payout when accumulated balance crosses the threshold.
- **Confirmation**: email required to set/change the payout address.
- **Backend**: operated **via Voltage**; launched February 2024, >1,000 daily payouts within months.
- **Costs**: no minimum, no Lightning-side fees.

For e#, this means exposing `mint@<domain>` via the LNURL-pay HTTP layer described in [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md)). Setting the threshold low aligns with the mint's keyset-liquidity threshold (`ln_liquidity_threshold_sats`) so each Braiins payout cleanly triggers a keyset rotation.

## What about LNURL-withdraw (LUD-03)?

LNURL-withdraw is a pull model — a service exposes a withdraw URL, and a wallet pulls funds by supplying a BOLT11 invoice. It would fit "pool pays sub-pool" only if the pool were willing to act as the pulling wallet — **no major pool advertises this today**. Both LN-paying pools are push.

LNURL-withdraw is more naturally relevant on the **mint → miner** side: e# could expose a withdraw endpoint that miners pull payouts from. That's a different design question. Note the security model: the `k1` nonce in LUD-03 is **bearer authorization** — anyone who can read the withdraw URL can withdraw, so distribution must be authenticated.

## Coverage matrix

| Pool | Receive rail e# must expose | Status |
|---|---|---|
| OCEAN | BOLT12 offer + BIP-322 signed address | Offer exists today; signed-address registration is new work |
| Braiins | Lightning Address (LUD-16 over LUD-06) | New work — see [[lnurl-payments-implementation-rust|implementation article]] ([implementation article](../concepts/lnurl-payments-implementation-rust.md)) |
| F2Pool / AntPool / ViaBTC / Luxor / Binance | On-chain (no LN payouts) | Outside this concept's scope |

## See Also

- [[mining-pool-payout-scheme-mathematics|Mining Pool Payout Scheme Mathematics]] ([Mining Pool Payout Scheme Mathematics](mining-pool-payout-scheme-mathematics.md)) — the scoring math behind how shares earn rewards (separate from delivery)
- [[mining-pool-payout-attacks-and-risks|Mining Pool Payout Attacks & Risks]] ([Mining Pool Payout Attacks & Risks](mining-pool-payout-attacks-and-risks.md)) — attack surface for payout schemes
- [[share-tokenization-landscape|Share Tokenization Landscape]] ([Share Tokenization Landscape](share-tokenization-landscape.md)) — how scored shares become bearer tokens
- [[bolt12-vs-lnurl-receive-rails|BOLT12 vs LNURL Receive Rails]] ([BOLT12 vs LNURL Receive Rails](../concepts/bolt12-vs-lnurl-receive-rails.md)) — the strategic framing of these two paths
- [[lightning-address|Lightning Address (LUD-16)]] ([Lightning Address (LUD-16)](../concepts/lightning-address.md)) — Braiins's required format
- [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md)) — implementing the Braiins side
- [[bip-322-signing-for-ocean|BIP-322 Signing for OCEAN]] ([BIP-322 Signing for OCEAN](../concepts/bip-322-signing-for-ocean.md)) — the OCEAN side: signing the registration message
- [[mint-liquidity-threshold-tuning|Mint Liquidity Threshold Tuning]] ([Mint Liquidity Threshold Tuning](../concepts/mint-liquidity-threshold-tuning.md)) — sizing the rotation trigger against pool push thresholds
- [[lnurl-extensions-and-pitfalls|LNURL Extensions & Pitfalls]] ([LNURL Extensions & Pitfalls](../concepts/lnurl-extensions-and-pitfalls.md)) — the LUD-03 k1-bearer property if e# ever exposes withdraw
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [OCEAN Lightning Payouts](../../raw/articles/2026-05-28-ocean-bolt12-payouts.md) — BOLT12 + BIP-322 + every-block trigger + on-chain fallback
- [Braiins Pool Lightning Address payouts](../../raw/articles/2026-05-28-braiins-pool-lightning-address-payouts.md) — Lightning Address + threshold + Voltage
- [LUD-03 LNURL-withdraw](../../raw/articles/2026-05-28-lud-03-lnurl-withdraw-spec.md) — pull model + k1-bearer security
