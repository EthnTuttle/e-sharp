---
title: "BOLT12 vs LNURL Receive Rails (and why e# needs both)"
category: concept
sources:
  - raw/articles/2026-05-28-bitcoin-magazine-bolt12-vs-lnurl.md
  - raw/articles/2026-05-28-bitcoin-optech-bolt12-offers.md
  - raw/articles/2026-05-28-phoenix-bolt12-release.md
  - raw/articles/2026-05-28-ocean-bolt12-payouts.md
  - raw/articles/2026-05-28-braiins-pool-lightning-address-payouts.md
created: 2026-05-28
updated: 2026-05-28
tags: [bolt12, lnurl, lightning-address, comparison, mining-pool, decision]
aliases: [bolt12 vs lnurl, dual rails, offer vs lightning address]
confidence: high
volatility: hot
verified: 2026-05-28
summary: "BOLT12 and LNURL solve the same 'reusable receive' problem with opposite trade-offs. The decisive fact for e#: of the two LN-paying mining pools, OCEAN supports only BOLT12 and Braiins supports only Lightning Address — so receiving from both requires both rails. Corroborated independently by two research agents."
---

# BOLT12 vs LNURL Receive Rails (and why e# needs both)

> The strategic question this whole research round was meant to answer: **the e# mint already exposes a reusable BOLT12 offer — why add LNURL?** The answer is empirical, not theoretical: the two mining pools that pay over Lightning today chose opposite protocols. The mint must speak both to be paid by both.

## The design trade-off

| Dimension | BOLT12 offer (already implemented) | LNURL-pay / Lightning Address (proposed) |
|---|---|---|
| Reusable receive | Yes (`lno1...`) | Yes (`user@domain`) |
| Server / domain required | **No** — onion messages over LN | **Yes** — HTTPS + DNS + TLS |
| Receiver privacy | Strong (blinded paths, no IP leak) | Domain host sees every payer IP + amount |
| Trust surface | Self-contained in the node | DNS + web host + TLS CA |
| Wallet send-support | Limited but growing — Phoenix, Strike, Zeus, Coinos, CLN, LDK, Eclair, LNDK-on-LND | **Near-ubiquitous** across LN wallets and custodial services |
| Spec status | Merged into BOLTs Oct 2024; CLN default Nov 2024 | Community spec (LUDs), not a BOLT; adoption-driven |

The Bitcoin Magazine framing is "coexisting, not replacing": BOLT12 fits personal/home users; LNURL fits businesses with HTTPS infra. **For a mint** (already a server with TLS), LNURL's "server burden" criticism essentially doesn't bite — the cost is marginal.

## The decisive fact: mining-pool reality

| Pool | LN payouts? | Protocol |
|---|---|---|
| **OCEAN** | Yes | **BOLT12 offers only** (with BIP-322 signed-message binding) |
| **Braiins Pool** | Yes (via Voltage, since Feb 2024, >1,000 daily) | **Lightning Address only** |
| F2Pool, AntPool, ViaBTC, Luxor, Binance Pool | No | On-chain only |

The two pools that pay over LN sit on opposite protocols. e# already covers OCEAN with its existing BOLT12 offer; adding LNURL covers Braiins. There is no third "compromise" rail that reaches both — the only way to be paid by both is to expose both.

Even pro-BOLT12 wallets concede LNURL is still dominant: Phoenix added BOLT12 support but **still defaults to BOLT11** because "BOLT12 is not yet well supported." Many Phoenix users sending to e# would still be pushing via LNURL-pay → BOLT11 even on a BOLT12-capable wallet.

## What this means for e#

- **Keep the BOLT12 offer** — it's the only OCEAN path and an aligned bet on where LN is going.
- **Add Lightning Address (LUD-16) on top of LNURL-pay (LUD-06)** — it's the only Braiins path and is near-ubiquitously sendable from any wallet.
- The mint's HTTP layer ends up serving the existing Cashu API plus `.well-known/lnurlp/<name>` plus the callback URL on the same listener and the same TLS terminator. The LDK node serves both rails (BOLT12 offer + BOLT11 invoice) — see [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md)).
- Document the operational dependency LNURL adds that BOLT12 doesn't: an always-online HTTPS endpoint backed by a DNS name. If the domain goes down, Braiins payouts can't reach the mint until it's back — BOLT12 payments continue regardless.

## What this does NOT add

LNURL-pay does not unlock OCEAN — OCEAN explicitly does not accept Lightning Address. The LNURL work is specifically a **Braiins-class payer addition**, not a universal one.

## See Also

- [[lnurl-pay-spec|LNURL-pay (LUD-06)]] ([LNURL-pay (LUD-06)](../concepts/lnurl-pay-spec.md))
- [[lightning-address|Lightning Address (LUD-16)]] ([Lightning Address (LUD-16)](../concepts/lightning-address.md))
- [[mining-pool-ln-payout-flows|Mining-Pool LN Payout Flows]] ([Mining-Pool LN Payout Flows](../concepts/mining-pool-ln-payout-flows.md)) — the OCEAN/Braiins mechanics in detail
- [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md))
- [[bitcoin-lightning-mint-operations|Bitcoin/Lightning/Mint Operations]] ([Bitcoin/Lightning/Mint Operations](../concepts/bitcoin-lightning-mint-operations.md)) — the existing BOLT12 offer is part of normal mint ops
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))
- [[lsps-protocol-stack|LSPS Protocol Stack]] ([LSPS Protocol Stack](../concepts/lsps-protocol-stack.md)) — standardized LSP protocols for inbound liquidity provisioning
- [[lightning-service-providers|Lightning Service Providers]] ([Lightning Service Providers](../topics/lightning-service-providers.md)) — LSP landscape and how it relates to payment receiving

## Sources

- [Bitcoin Magazine: BOLT12 vs LNURL](../../raw/articles/2026-05-28-bitcoin-magazine-bolt12-vs-lnurl.md) — design framing, DNS-centralization critique
- [Bitcoin Optech — Offers](../../raw/articles/2026-05-28-bitcoin-optech-bolt12-offers.md) — BOLT12 spec status and dates
- [Phoenix BOLT12 release](../../raw/articles/2026-05-28-phoenix-bolt12-release.md) — wallet-vendor concession that ecosystem is incomplete
- [OCEAN Lightning Payouts](../../raw/articles/2026-05-28-ocean-bolt12-payouts.md) — BOLT12-only path
- [Braiins Pool Lightning Address payouts](../../raw/articles/2026-05-28-braiins-pool-lightning-address-payouts.md) — Lightning Address path
