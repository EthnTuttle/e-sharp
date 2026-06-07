---
title: "LNURL Tooling Reference"
category: reference
sources:
  - raw/repos/2026-05-28-benthecarman-lnurl-server.md
  - raw/repos/2026-05-28-lnurl-rs-crate.md
  - raw/repos/2026-05-28-ldk-node-bolt11payment.md
  - raw/repos/2026-05-28-cashu-lnurl-thesimplekid.md
  - raw/repos/2026-05-28-andrerfneves-lightning-address.md
  - raw/articles/2026-05-28-lightningaddress-com-adoption.md
created: 2026-05-28
updated: 2026-05-28
tags: [reference, lnurl, lightning-address, rust, crates, bridge-servers]
aliases: [lnurl tools, ehash lnurl crates, lightning address servers]
confidence: high
volatility: hot
verified: 2026-05-28
summary: "Tool index for adding LNURL-pay / Lightning Address to ehash-mint: Rust crates, server templates, alternative bridge implementations, and the wallet-compatibility resources."
---

# LNURL Tooling Reference

> Quick index of the concrete tools referenced in the [LNURL payment-receiving playbook](../topics/ehash-lnurl-payment-receiving.md). Each row: tool — role — e# note.

## Rust crates

| Crate | Role | e# note |
|---|---|---|
| [lnurl-rs](https://crates.io/crates/lnurl-rs) ([docs.rs](https://docs.rs/lnurl-rs/latest/lnurl/)) | LUD-06/16 wire types: `PayResponse`, `LnURLPayInvoice`, `metadata_hash()` | Use `PayResponse::metadata_hash()` as the description_hash source — guarantees byte-identity |
| [ldk-node](https://docs.rs/ldk-node/latest/ldk_node/) | The Lightning node already embedded via `cdk-ldk-node` | `bolt11_payment().receive(amount_msat, &Bolt11InvoiceDescription::Hash(...), expiry_secs)` |
| [lightning-invoice](https://docs.rs/lightning-invoice/) | Provides `Bolt11InvoiceDescription` enum with `Hash` variant | The carrier for the LUD-06 description_hash binding |
| [axum](https://docs.rs/axum/) | HTTP layer alongside the existing Cashu API | What `benthecarman/lnurl-server` uses; pair with `tower-http::cors` |

## Reference server implementations

| Repo | Stack | Use as |
|---|---|---|
| [benthecarman/lnurl-server](https://github.com/benthecarman/lnurl-server) | axum 0.6 + tokio + sled + lnurl-rs (LND backend) | **Primary template** — clone route structure, swap LND for ldk-node |
| [thesimplekid/cashu-lnurl](https://github.com/thesimplekid/cashu-lnurl) | LNURL → Cashu over Nostr DM (CLN-RPC backend) | Architectural validation: call LN node directly, not the mint-quote API |
| [edouardparis/rust-lnurl](https://github.com/edouardparis/rust-lnurl) | Older LNURL helper crate | Fallback only — `lnurl-rs` is more current |

## Bridge / fallback paths (non-native)

If implementing the native HTTP layer in `ehash-mint` is delayed, these route a Lightning Address into the LDK node externally:

- [Satdress](https://github.com/fiatjaf/satdress) — federated, non-custodial Lightning Address server
- BridgeAddr — DNS bridge for an existing LN node
- [LNbits](https://lnbits.com/) — extensions ecosystem; includes Lightning Address
- [BTCPay Server](https://btcpayserver.org/) — also exposes a Lightning Address plugin
- Ligess, LnMe, PHP Lightning Address — minimal personal servers per [lightningaddress.com](https://lightningaddress.com/)

## Specs (LUD documents)

| LUD | Topic | Status for e# |
|---|---|---|
| [LUD-01](https://github.com/lnurl/luds/blob/luds/01.md) | bech32 LNURL + tag dispatch | Awareness only; e# uses Lightning Address, not raw bech32 |
| [LUD-03](https://github.com/lnurl/luds/blob/luds/03.md) | LNURL-withdraw (pull) | Not for upstream pools today; relevant if e# offers miner-pull payouts |
| [LUD-06](https://github.com/lnurl/luds/blob/luds/06.md) | LNURL-pay base spec | Required |
| [LUD-09](https://github.com/lnurl/luds/blob/luds/09.md) | `successAction` | Cheap win: return a message to payers |
| [LUD-12](https://github.com/lnurl/luds/blob/luds/12.md) | `commentAllowed` | **Most valuable extension** — pool memo field |
| [LUD-16](https://github.com/lnurl/luds/blob/luds/16.md) | Lightning Address | Required |
| [LUD-18](https://github.com/lnurl/luds/blob/luds/18.md) | `payerData` (description_hash modification) | Defer — adds complexity, breaks naive impls |
| [LUD-21](https://github.com/lnurl/luds/blob/luds/21.md) | Payment verification | Optional; `lnurl-server` exposes it |

## Wallet & adoption resources

- [lightningaddress.com](https://lightningaddress.com/) — adoption pitch, sender/receiver wallet list, endorsed self-hosting servers
- [andrerfneves/lightning-address](https://github.com/andrerfneves/lightning-address) — 40+ wallet compatibility matrix, CORS/HTTPS requirements

## Mining-pool payout docs (primary)

| Pool | Doc | Required receive format |
|---|---|---|
| [OCEAN](https://ocean.xyz/docs/lightning) | Lightning payouts (BOLT12 + BIP-322) | BOLT12 offer + signed address (not LNURL) |
| [Braiins Pool](https://academy.braiins.com/en/braiins-pool/rewards-and-payouts/) | Rewards & Payouts | Lightning Address (via Voltage) |

## See Also

- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))
- [[deployment-tooling-reference|Deployment Tooling Reference]] ([Deployment Tooling Reference](../references/deployment-tooling-reference.md)) — the deployment-side tool list

## Sources

- Aggregated from the 2026-05-28 LNURL research round; see [raw/_index.md](../../raw/_index.md) for the full source list backing each tool.
