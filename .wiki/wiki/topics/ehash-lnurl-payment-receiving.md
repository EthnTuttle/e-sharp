---
title: "e# LNURL Payment-Receiving Playbook"
category: topic
sources:
  - raw/articles/2026-05-28-lud-06-lnurl-pay-spec.md
  - raw/articles/2026-05-28-lud-16-lightning-address-spec.md
  - raw/articles/2026-05-28-lud-01-bech32-and-lud-index.md
  - raw/articles/2026-05-28-lud-03-lnurl-withdraw-spec.md
  - raw/articles/2026-05-28-lnurl-pay-extensions-09-12-18.md
  - raw/articles/2026-05-28-lightningaddress-com-adoption.md
  - raw/articles/2026-05-28-phlip9-lightning-address-notes.md
  - raw/articles/2026-05-28-bitcoin-magazine-bolt12-vs-lnurl.md
  - raw/articles/2026-05-28-bitcoin-optech-bolt12-offers.md
  - raw/articles/2026-05-28-ocean-bolt12-payouts.md
  - raw/articles/2026-05-28-braiins-pool-lightning-address-payouts.md
  - raw/articles/2026-05-28-phoenix-bolt12-release.md
  - raw/repos/2026-05-28-benthecarman-lnurl-server.md
  - raw/repos/2026-05-28-lnurl-rs-crate.md
  - raw/repos/2026-05-28-ldk-node-bolt11payment.md
  - raw/repos/2026-05-28-cashu-lnurl-thesimplekid.md
  - raw/repos/2026-05-28-andrerfneves-lightning-address.md
created: 2026-05-28
updated: 2026-05-28
tags: [lnurl, lightning-address, bolt12, mining-pool, ehash-mint, payment-receiving, playbook]
aliases: [ehash payment receiving, lnurl playbook, pool payout receiving]
confidence: high
volatility: warm
verified: 2026-05-28
summary: "End-to-end synthesis: e# already exposes a reusable BOLT12 offer (covers OCEAN payouts); adding a Lightning Address (LUD-16 over LUD-06) covers Braiins payouts. Both rails are needed because the two LN-paying mining pools picked opposite protocols. Concrete Rust recipe over cdk-ldk-node included."
---

# e# LNURL Payment-Receiving Playbook

> **The one-sentence answer.** Keep the existing reusable BOLT12 offer (it's the only OCEAN path); add a Lightning Address served by LNURL-pay over the embedded LDK node (it's the only Braiins path). The two LN-paying mining pools today picked opposite protocols, and there is no single rail that reaches both.

## Today's state of the mint

`ehash-mint` already runs an LDK node via **cdk-ldk-node** (`crates/ehash-mint/src/ldk/mod.rs`):

- On startup it calls `bolt12_payment().receive_variable_amount(description, None)` to create a **reusable, variable-amount BOLT12 offer** (`lno1...`, no expiry).
- An HTTP endpoint exposes the offer (`Bolt12State` is passed into the HTTP server).
- An incoming BOLT12 payment triggers the keyset-rotation state machine.
- The dev env (`crates/ehash-dev/src/services/cln.rs`, plus `e2e_bolt12_rotation.rs`) drives this with CLN paying the offer.

What is missing: any way for an upstream payer that can't or won't send BOLT12 to fund the mint.

## Why both rails

The decisive evidence (corroborated by two independent research agents) is empirical, not theoretical:

| Pool | LN payouts | Required receive format |
|---|---|---|
| OCEAN | Every block, fallback on-chain at ≈0.01 BTC | **BOLT12 offer + BIP-322 signed address** (no LNURL accepted) |
| Braiins Pool | Threshold-triggered, via Voltage, >1k/day | **Lightning Address** (LUD-16) |
| F2Pool / AntPool / ViaBTC / Luxor / Binance | No LN payouts | (on-chain only) |

The two LN-capable pools sit on opposite protocols. Even on the wallet side, Phoenix added BOLT12 but **still defaults to BOLT11** because "BOLT12 is not yet well supported" — so even some BOLT12-capable senders push via LNURL-pay → BOLT11 anyway. See [[bolt12-vs-lnurl-receive-rails|BOLT12 vs LNURL Receive Rails]] ([BOLT12 vs LNURL Receive Rails](../concepts/bolt12-vs-lnurl-receive-rails.md)).

## The plan

### 1. Lightning Address surface

Expose `mint@<domain>` via two endpoints alongside the existing Cashu HTTP API:

- `GET /.well-known/lnurlp/{name}` → serializes an `lnurl::pay::PayResponse` (LUD-06 + LUD-16: include `["text/identifier","{name}@{domain}"]` in metadata).
- `GET /lnurlp/callback/{name}?amount=<msat>` → returns `{ pr: <bolt11>, routes: [] }`.

Mechanics in [[lnurl-pay-spec|LNURL-pay (LUD-06)]] ([LNURL-pay (LUD-06)](../concepts/lnurl-pay-spec.md)) and [[lightning-address|Lightning Address (LUD-16)]] ([Lightning Address (LUD-16)](../concepts/lightning-address.md)).

### 2. Invoice generation over ldk-node

The callback's BOLT11 invoice comes from the **same `cdk-ldk-node` handle the BOLT12 offer already uses** — not from the Cashu mint-quote API (which can't set `description_hash`). The key call:

```rust
let desc = Bolt11InvoiceDescription::Hash(Sha256::from_byte_array(pay_resp.metadata_hash()));
let invoice = node.bolt11_payment().receive(amount_msat, &desc, expiry_secs)?;
```

The reference template is `benthecarman/lnurl-server` — clone the route shape, swap the LND tonic call for the ldk-node call above. Full recipe in [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md)).

### 3. Extensions (cheap wins)

- **LUD-12 commentAllowed** — give Braiins / pools a memo field on each payment (e.g. payout cycle).
- **LUD-09 successAction.message** — return an acknowledgement to the payer.

Defer LUD-18 payerData (it modifies the description_hash and adds complexity). Details in [[lnurl-extensions-and-pitfalls|LNURL Extensions & Pitfalls]] ([LNURL Extensions & Pitfalls](../concepts/lnurl-extensions-and-pitfalls.md)).

### 4. Operations

The Lightning Address endpoints sit on the same listener and behind the same reverse proxy as the Cashu API. They require:

- HTTPS with a valid WebPKI cert on `<domain>` — handled by the Caddy/nginx layer from [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md)).
- CORS headers on the well-known + callback paths.
- Public reachability of the callback URL.

The operational dependency LNURL adds and BOLT12 doesn't: **an always-online HTTPS endpoint backed by a DNS name**. If the domain or proxy goes down, Braiins payouts stall until restored; BOLT12 payments continue (onion-message-based, no HTTPS dependency).

### 5. Glue to keyset lifecycle

An incoming BOLT11 payment to one of the LNURL-generated invoices fires the same `Event::PaymentReceived` as a BOLT12 payment — and `cdk-ldk-node` already broadcasts a unified `PaymentIdentifier` (BOLT11→`PaymentHash`, BOLT12→`OfferId`) that e# subscribes to via `wait_payment_event()`. No new event-loop code is needed; a `HashMap<PaymentHash, LnurlInvoiceMeta>` side-table is enough to distinguish "LNURL-originated BOLT11 → rotate" from ad-hoc payments. Full mechanics in [[ldk-node-payment-event-glue|ldk-node Payment Event Glue]] ([ldk-node Payment Event Glue](../concepts/ldk-node-payment-event-glue.md)).

For threshold tuning — sizing `ln_liquidity_threshold_sats` against Braiins's push threshold — see [[mint-liquidity-threshold-tuning|Mint Liquidity Threshold Tuning]] ([Mint Liquidity Threshold Tuning](../concepts/mint-liquidity-threshold-tuning.md)) (anchored on Calle's `ecash-pol` monthly-epoch + 1%-LN-float principles; Braiins's specific UI defaults remain to be confirmed empirically).

### 6. OCEAN-specific work (parallel, not LNURL)

This LNURL work does not unlock OCEAN — OCEAN doesn't accept Lightning Address. For OCEAN, the new work beyond the existing offer is producing a **BIP-322 signature** over OCEAN's fixed message template (`Configure OCEAN payout to <BOLT12> at block <height>`), binding an on-chain address to the offer. The wrinkle: `ldk-node` doesn't expose its on-chain wallet's signer, so this needs either an upstream PR or a side-channel signing seed — see [[bip-322-signing-for-ocean|BIP-322 Signing for OCEAN]] ([BIP-322 Signing for OCEAN](../concepts/bip-322-signing-for-ocean.md)). Broader OCEAN flow in [[mining-pool-ln-payout-flows|Mining-Pool LN Payout Flows]] ([Mining-Pool LN Payout Flows](../concepts/mining-pool-ln-payout-flows.md)).

### 7. Payment verification (LUD-21)

The mint can optionally serve a verify URL alongside the LNURL-pay callback so wallets (Alby, Phoenix) and upstream pool operators can poll for settlement and retrieve the preimage. The pattern is `/verify/{desc_hash}/{pay_hash}` with a desc_hash-binding check to prevent cross-invoice preimage probing. See [[lud-21-payment-verification|LUD-21 Payment Verification]] ([LUD-21 Payment Verification](../concepts/lud-21-payment-verification.md)).

### 8. Hosting (NixOS + Caddy)

The mint's domain, TLS, and CORS setup follow the deployment-side reverse-proxy decision. The concrete NixOS-Caddy-ACME wiring (subdomain vs apex `handle_path /.well-known/lnurlp/*`, Let's Encrypt staging during bring-up to avoid the 5-duplicate-certs/7-days lockout, when DNS-01 is needed) is in [[lightning-address-domain-and-https|Lightning Address Domain & HTTPS]] ([Lightning Address Domain & HTTPS](../concepts/lightning-address-domain-and-https.md)).

## What this playbook does NOT cover

- **LNURL-withdraw (LUD-03)** — pull model. No major pool exposes a withdraw URL today; this is more relevant if e# ever lets miners pull payouts. The `k1`-as-bearer property is the security caveat.
- **Privacy & domain trust** — the LNURL host sees every payer IP + amount; LDK's BOLT12 path uses blinded onion messages. Documented in the BOLT12-vs-LNURL article.
- **Implementation alternative: front the LDK node with LNbits/BTCPay/Satdress** instead of native code (faster to ergonomic-adoption parity). See [[deployment-tooling-reference|Deployment Tooling Reference]] ([Deployment Tooling Reference](../references/deployment-tooling-reference.md)) and the [[lnurl-tooling-reference|LNURL Tooling Reference]] ([LNURL Tooling Reference](../references/lnurl-tooling-reference.md)).

## See Also

### Core LNURL concepts
- [[lnurl-pay-spec|LNURL-pay (LUD-06)]] ([LNURL-pay (LUD-06)](../concepts/lnurl-pay-spec.md))
- [[lightning-address|Lightning Address (LUD-16)]] ([Lightning Address (LUD-16)](../concepts/lightning-address.md))
- [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md))
- [[bolt12-vs-lnurl-receive-rails|BOLT12 vs LNURL Receive Rails]] ([BOLT12 vs LNURL Receive Rails](../concepts/bolt12-vs-lnurl-receive-rails.md))
- [[mining-pool-ln-payout-flows|Mining-Pool LN Payout Flows]] ([Mining-Pool LN Payout Flows](../concepts/mining-pool-ln-payout-flows.md))
- [[lnurl-extensions-and-pitfalls|LNURL Extensions & Pitfalls]] ([LNURL Extensions & Pitfalls](../concepts/lnurl-extensions-and-pitfalls.md))
- [[lnurl-tooling-reference|LNURL Tooling Reference]] ([LNURL Tooling Reference](../references/lnurl-tooling-reference.md))

### Gap-closing follow-ups (2026-05-28)
- [[bip-322-signing-for-ocean|BIP-322 Signing for OCEAN]] ([BIP-322 Signing for OCEAN](../concepts/bip-322-signing-for-ocean.md)) — closes the OCEAN registration gap
- [[lud-21-payment-verification|LUD-21 Payment Verification]] ([LUD-21 Payment Verification](../concepts/lud-21-payment-verification.md)) — settlement polling for wallets and pool operators
- [[lightning-address-domain-and-https|Lightning Address Domain & HTTPS]] ([Lightning Address Domain & HTTPS](../concepts/lightning-address-domain-and-https.md)) — NixOS/Caddy/ACME concrete wiring
- [[ldk-node-payment-event-glue|ldk-node Payment Event Glue]] ([ldk-node Payment Event Glue](../concepts/ldk-node-payment-event-glue.md)) — unifying BOLT11+BOLT12 into the rotation trigger
- [[mint-liquidity-threshold-tuning|Mint Liquidity Threshold Tuning]] ([Mint Liquidity Threshold Tuning](../concepts/mint-liquidity-threshold-tuning.md)) — sizing `ln_liquidity_threshold_sats`

### Cross-domain
- [[bitcoin-lightning-mint-operations|Bitcoin/Lightning/Mint Operations]] ([Bitcoin/Lightning/Mint Operations](../concepts/bitcoin-lightning-mint-operations.md)) — the BOLT12 path already in production
- [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md)) — TLS + CORS for the new endpoints
- [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md)) — BIP-322 side-channel seed and DNS-01 API tokens
- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md)) — the deployment context

## Sources

This topic synthesizes all 16 sources ingested in the 2026-05-28 LNURL research round; see the per-concept articles above for the specific source backing each section, and [raw/_index.md](../../raw/_index.md) for the full source list.
