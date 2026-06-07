---
title: "ldk-node Bolt11Payment — receive API (docs.rs)"
source: "https://docs.rs/ldk-node/latest/ldk_node/payment/struct.Bolt11Payment.html"
type: repos
ingested: 2026-05-28
tags: [rust, ldk-node, bolt11, receive, description-hash, api]
summary: "Canonical ldk-node Bolt11Payment surface for receiving BOLT11 invoices. The description_hash is encoded inside Bolt11InvoiceDescription::Hash, not a separate parameter — direct fit for LNURL-pay."
credibility: high
---

# ldk-node Bolt11Payment — receive API

Official docs. The exact API the LNURL-pay callback in `ehash-mint` will call.

## Key findings

**Four receive methods, exact signatures:**

```rust
pub fn receive(
    &self, amount_msat: u64,
    description: &Bolt11InvoiceDescription,
    expiry_secs: u32,
) -> Result<Bolt11Invoice, Error>

pub fn receive_variable_amount(
    &self,
    description: &Bolt11InvoiceDescription,
    expiry_secs: u32,
) -> Result<Bolt11Invoice, Error>

pub fn receive_for_hash(
    &self, amount_msat: u64,
    description: &Bolt11InvoiceDescription,
    expiry_secs: u32,
    payment_hash: PaymentHash,
) -> Result<Bolt11Invoice, Error>

pub fn receive_variable_amount_for_hash(
    &self,
    description: &Bolt11InvoiceDescription,
    expiry_secs: u32,
    payment_hash: PaymentHash,
) -> Result<Bolt11Invoice, Error>
```

- **Key insight**: description_hash is **NOT a separate parameter** — it's encoded inside the `Bolt11InvoiceDescription` enum (`Direct(String)` and `Hash(...)` variants per LDK's `lightning-invoice` crate).
- **For LNURL-pay compliance**: construct `Bolt11InvoiceDescription::Hash(Sha256::hash(metadata_bytes))` and pass it to `receive()` with the amount from the LNURL callback's `amount` query param.
- ldk-node landed description-hash support in PR #438; any reasonably recent version works.
- **`receive_for_hash` is for externally-supplied payment hashes (HODL invoices) — do NOT use it for LNURL-pay.**

## Relevance to e#

`crates/ehash-mint/src/ldk/mod.rs` already uses `bolt12_payment().receive_variable_amount(...)`. The LNURL callback will use the parallel `bolt11_payment().receive(amount_msat, &Bolt11InvoiceDescription::Hash(metadata_hash), expiry_secs)` — same `cdk-ldk-node` handle, just the BOLT11 side instead of BOLT12.
