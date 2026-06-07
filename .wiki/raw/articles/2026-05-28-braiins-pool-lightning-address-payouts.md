---
title: "Braiins Pool — Lightning Address payouts (via Voltage)"
source: "https://bitronics.store/how-to-mine-bitcoin-from-home-connecting-your-home-miner-to-braiins-pool/"
type: articles
ingested: 2026-05-28
tags: [braiins, mining-pool, lightning-address, voltage, payouts, threshold]
summary: "Braiins Pool pays out to a Lightning Address (user@domain) configured in the dashboard with a threshold trigger. Backend operated via Voltage; >1,000 daily payouts. No minimum, no Lightning fees."
credibility: medium
secondary_source: "https://academy.braiins.com/en/braiins-pool/rewards-and-payouts/"
---

# Braiins Pool — Lightning Address payouts

Third-party walkthrough reproducing the Braiins dashboard UI, corroborated by Braiins Academy and Bitcoin Magazine.

## Key findings

- Braiins accepts **a Lightning Address** (e.g. `[email protected]`) configured in the dashboard under "Bitcoin Account (BTC) → Lightning Payout."
- Configurable **Trigger Type = Threshold** with a sat amount — push-payout when accumulated balance crosses the threshold.
- Confirmation via email required to set/change the payout address.
- Backend operated **via Voltage** (Lightning infra provider) — launched February 2024, >1,000 daily payouts within months.
- **No minimum, no fees on the Lightning side.**

## Relevance to e#

The de-facto template for "pool pays sub-pool over LN" today. Confirms that the practical receiving format Braiins-class pools push to is **LUD-16 Lightning Address** — not BOLT12 (yet) and not LNURL-withdraw. This is the load-bearing reason e# needs LNURL: to capture Braiins payouts, the mint must expose `mint@<domain>`.
