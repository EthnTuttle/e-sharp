---
title: "LNURL Extensions & Implementation Pitfalls"
category: concept
sources:
  - raw/articles/2026-05-28-lnurl-pay-extensions-09-12-18.md
  - raw/articles/2026-05-28-lud-03-lnurl-withdraw-spec.md
  - raw/articles/2026-05-28-lud-01-bech32-and-lud-index.md
  - raw/articles/2026-05-28-phlip9-lightning-address-notes.md
created: 2026-05-28
updated: 2026-05-28
tags: [lnurl, extensions, pitfalls, lud-09, lud-12, lud-18, lud-03, k1-bearer, description-hash]
aliases: [lnurl gotchas, lud-12 comment, lud-18 payer-data]
confidence: high
volatility: warm
verified: 2026-05-28
summary: "Useful LUD-06 extensions (LUD-09 successAction, LUD-12 comment, LUD-18 payerData), the pull-model LNURL-withdraw (LUD-03) and its k1-bearer property, and the small set of implementation traps every LNURL receiver hits."
---

# LNURL Extensions & Implementation Pitfalls

> Beyond the base [[lnurl-pay-spec|LUD-06 contract]] ([LUD-06 contract](../concepts/lnurl-pay-spec.md)), three optional extensions are common enough to matter, one related spec (LUD-03 withdraw) sets a different model, and a handful of implementation traps catch nearly every new LNURL receiver.

## Extensions worth supporting

### LUD-12 — `commentAllowed` (highest value for e#)

Service advertises support by adding `"commentAllowed": <max_chars>` to the initial payRequest JSON. The wallet appends `&comment=<string>` to the callback URL. Effective max is bounded by ~2000-char URL limit minus other params.

For e#, this is the **most useful extension to support first**: it gives upstream pools a memo field on each funding payment (e.g. which payout cycle or miner cohort the payment relates to). Cheap to implement; concrete operational win.

### LUD-09 — `successAction`

Optional object alongside `pr` in the callback response. Tag types: `message` (≤144 char user-visible string), `url` (description + URL, **domain MUST match callback domain**), `aes` (LUD-10 extension). Wallets MUST reject the payment if they don't recognize the tag.

Worth supporting `successAction.message` to return e.g. a payment-acknowledgement or melt-status note to the payer. Cheap.

### LUD-18 — `payerData` (defer)

Service can request payer identity via a `payerData` descriptor (`name`, `pubkey`, `identifier`, `email`, `auth`). Wallet sends `&payerdata=<url-encoded JSON>`.

**The subtle hash modification**: when payerData is sent, the service MUST append the URL-decoded payerdata JSON to the metadata string **before** computing `sha256` for the BOLT11 `description_hash`. The wallet does the same. **This breaks naive LUD-06 implementations that didn't account for it.**

Defer until a specific upstream payer (e.g. an OCEAN-style identity-bound flow) requires it.

## LUD-03 LNURL-withdraw — different model, security caveat

LUD-03 is the pull counterpart: a service exposes a withdraw URL; a wallet GETs the metadata, constructs a BOLT11 invoice ≤ `maxWithdrawable`, and GETs `callback?k1=…&pr=<invoice>` to be paid.

Key properties differing from LUD-06:
- Amounts in msat (same trap as LUD-06).
- **No `description_hash` binding** — withdraw doesn't require it.
- **`k1` is bearer authorization**: per the spec, "service will withdraw funds to anyone who can provide a valid ephemeral `k1`." The URL itself is spendable — anyone who can read it can withdraw.

No major mining pool exposes a withdraw URL today, so this isn't part of the upstream-receiving story. It is relevant if e# ever exposes a withdraw endpoint to *miners*: the URL distribution must be authenticated (LNURL-auth, email gating, signed link) or the funds are anyone-take. See [[mining-pool-ln-payout-flows|Mining-Pool LN Payout Flows]] ([Mining-Pool LN Payout Flows](../concepts/mining-pool-ln-payout-flows.md)).

## Implementation pitfalls every receiver hits

1. **Description-hash byte-identity**. The bytes hashed for the BOLT11 `h` tag must be byte-identical to the `metadata` string returned in the descriptor JSON — any whitespace re-serialization breaks the hash. Use `lnurl-rs::PayResponse::metadata_hash()` (or equivalent) to derive the hash from the same source as the served JSON; do not re-hash a separately-built string.
2. **Millisatoshi vs satoshi**. `minSendable`/`maxSendable` and the callback `amount` parameter are all msat. The off-by-1000 error is silent — the invoice generates fine, the wallet may or may not flag it.
3. **CORS + HTTPS**. Browser wallets refuse without proper CORS headers. Clearnet requires a valid WebPKI cert. The mint's existing reverse proxy ([[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md))) handles both — make sure CORS is enabled on the `.well-known/lnurlp/*` and callback paths.
4. **Invoice expiry**. The BOLT11 invoice expiry must be longer than the payer's pay-attempt window; too-short and inflight payments fail.
5. **Unknown-username error path**. Return a `{"status":"ERROR","reason":"..."}` JSON for unknown Lightning Address usernames, not a 404 with an HTML body — wallets expect the LNURL error shape.
6. **payerData hash modification** (if you implement LUD-18) — see above.

## See Also

- [[lnurl-pay-spec|LNURL-pay (LUD-06)]] ([LNURL-pay (LUD-06)](../concepts/lnurl-pay-spec.md))
- [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md)) — `metadata_hash()` is the safe binding
- [[lightning-address|Lightning Address (LUD-16)]] ([Lightning Address (LUD-16)](../concepts/lightning-address.md))
- [[mining-pool-ln-payout-flows|Mining-Pool LN Payout Flows]] ([Mining-Pool LN Payout Flows](../concepts/mining-pool-ln-payout-flows.md)) — context for the LUD-03 model
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [LNURL-pay extensions (LUD-09/12/18)](../../raw/articles/2026-05-28-lnurl-pay-extensions-09-12-18.md) — the three useful extensions and the payerData hash gotcha
- [LUD-03 LNURL-withdraw](../../raw/articles/2026-05-28-lud-03-lnurl-withdraw-spec.md) — pull model + k1-bearer
- [LUD-01 bech32 & LUD index](../../raw/articles/2026-05-28-lud-01-bech32-and-lud-index.md) — tag dispatch, LUD landscape
- [phlip9 Lightning Address notes](../../raw/articles/2026-05-28-phlip9-lightning-address-notes.md) — practitioner traps
