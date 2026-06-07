---
title: "Lightning Address (LUD-16)"
category: concept
sources:
  - raw/articles/2026-05-28-lud-16-lightning-address-spec.md
  - raw/articles/2026-05-28-lightningaddress-com-adoption.md
  - raw/repos/2026-05-28-andrerfneves-lightning-address.md
  - raw/articles/2026-05-28-phlip9-lightning-address-notes.md
created: 2026-05-28
updated: 2026-05-28
tags: [lightning-address, lud-16, well-known, lnurl, adoption, hosting]
aliases: [lud-16, lightning address, user@domain]
confidence: high
volatility: warm
verified: 2026-05-28
summary: "Lightning Address is a thin convention: user@domain resolves to https://domain/.well-known/lnurlp/<user>, returning a standard LNURL-pay payRequest. No new protocol, no bech32. The ergonomic identifier near-universally supported by LN wallets — and the format Braiins Pool pushes payouts to."
---

# Lightning Address (LUD-16)

> Lightning Address layers a human-readable identifier (`mint@ehash.example`) over [[lnurl-pay-spec|LNURL-pay]] ([LNURL-pay](../concepts/lnurl-pay-spec.md)) via a fixed `.well-known` URL. There is no separate wire format and no bech32 encoding — just the resolution convention.

## The resolution

- **Format**: `<username>@<domain>`. Username charset is **strict**: `a-z0-9-_.` lowercase only (stricter than RFC 5321 email). Optional `+tag` suffix (`user+tag@domain` → `.well-known/lnurlp/user+tag`; service SHOULD strip the tag).
- **Clearnet** wallet does `GET https://<domain>/.well-known/lnurlp/<username>`.
- **Onion** uses `http://`.
- The response MUST be the same `payRequest` JSON as LUD-06 step 3. The Lightning Address spec adds **one** requirement on top: the LUD-06 `metadata` must include either `["text/identifier", "user@domain"]` or `["text/email", "user@domain"]` so the receiver's identity is bound into the description_hash.

That's it. Everything else — the callback, the BOLT11 invoice, the description_hash binding — is the LUD-06 mechanics.

## Why use it

- **Near-universal wallet support**: Phoenix, Breez, BlueWallet, Wallet of Satoshi, Alby, Strike, ZBD, Coinos, LNbits, Zeus, Sparrow, ThunderHub, Blixt and dozens more send to Lightning Addresses. This is the ergonomic win.
- **Braiins Pool pays payouts to a Lightning Address** — see [[mining-pool-ln-payout-flows|Mining-Pool LN Payout Flows]] ([Mining-Pool LN Payout Flows](../concepts/mining-pool-ln-payout-flows.md)). Practical reason e# needs one.
- **Crosses wallet silos** — works regardless of either side's wallet, like email.

## What hosting requires

- **HTTPS with a valid WebPKI cert** on the mint's domain (clearnet).
- **CORS headers** for browser-wallet interop — browsers refuse without them.
- **Public reachability** at the callback URL.
- A small HTTP layer that serializes the `payRequest` JSON and a callback that mints a BOLT11 invoice with the right description_hash.

The HTTPS + CORS + public reachability requirements fit naturally next to the existing Cashu HTTP API on `:8092`. The same reverse proxy that fronts the Cashu API (Caddy/nginx, see the deployment-tooling article [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md))) terminates TLS for the Lightning Address endpoints too.

## Alternatives to native hosting

If implementing the HTTP layer in `ehash-mint` is delayed, **bridge servers** route the well-known to an existing LN node: Satdress (federated, non-custodial), BridgeAddr, LNbits, BTCPay Server. Slower to ergonomic-adoption parity than native, but viable as an interim.

## See Also

- [[lnurl-pay-spec|LNURL-pay (LUD-06)]] ([LNURL-pay (LUD-06)](../concepts/lnurl-pay-spec.md)) — the spec under the well-known URL
- [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md)) — code recipe over ldk-node
- [[bolt12-vs-lnurl-receive-rails|BOLT12 vs LNURL Receive Rails]] ([BOLT12 vs LNURL Receive Rails](../concepts/bolt12-vs-lnurl-receive-rails.md)) — why e# needs both
- [[mining-pool-ln-payout-flows|Mining-Pool LN Payout Flows]] ([Mining-Pool LN Payout Flows](../concepts/mining-pool-ln-payout-flows.md)) — Braiins's push-payout format
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [LUD-16 Lightning Address](../../raw/articles/2026-05-28-lud-16-lightning-address-spec.md) — the spec
- [lightningaddress.com](../../raw/articles/2026-05-28-lightningaddress-com-adoption.md) — adoption & self-hosting servers
- [andrerfneves/lightning-address](../../raw/repos/2026-05-28-andrerfneves-lightning-address.md) — 40+ wallet compatibility matrix, CORS/HTTPS reqs
- [phlip9 Lightning Address notes](../../raw/articles/2026-05-28-phlip9-lightning-address-notes.md) — engineering checklist
