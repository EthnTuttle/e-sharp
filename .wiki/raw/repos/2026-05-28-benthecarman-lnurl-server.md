---
title: "lnurl-server (benthecarman) — Rust LNURL-pay server reference impl"
source: "https://github.com/benthecarman/lnurl-server"
type: repos
ingested: 2026-05-28
tags: [rust, lnurl-server, axum, lnurl-rs, lnd, template, reference-implementation]
summary: "Complete, simple Rust LNURL-pay server in ~5 source files. axum 0.6 + tokio + sled + lnurl-rs + lightning-invoice. Backend is LND; swap the invoice-generation call for ldk-node and the route layer is reusable."
credibility: high
---

# lnurl-server (benthecarman) — Rust LNURL-pay server

Primary, working reference implementation, actively maintained (v0.3.0 Sept 2025). The closest existing template for e#.

## Key findings

- **~5 source files**: `main.rs`, `config.rs`, `routes.rs`, `db.rs`, `subscriber.rs` — direct template structure.
- **Stack**: axum 0.6 + tokio + sled (embedded DB). Uses `lnurl-rs 0.9.0` for protocol types, `lightning-invoice 0.33.2`, `bitcoin 0.32.7`.
- **Routes**:
  - `GET /.well-known/lnurlp/{name}` → returns `PayResponse` JSON
  - `GET /get-invoice/{hash}` → callback that produces BOLT11
  - `GET /verify/{desc_hash}/{pay_hash}` → LNURL-verify (LUD-21)
- **Metadata format** is the LUD-16 standard string: `[["text/identifier","{name}@{domain}"],["text/plain","Sats for {name}"]]`. Callback URL is keyed by `sha256(metadata)`.
- **Description-hash binding** (load-bearing): when generating the LND invoice it sets `description_hash: desc_hash.to_byte_array().to_vec()` where `desc_hash = sha256(metadata)`.
- **Backend is LND-only** (`tonic_openssl_lnd`). To target ldk-node, **only the invoice-generation call needs swapping** — the route layer is reusable.

## Relevance to e#

The closest reference template available — clone the route structure, swap the LND tonic call for `ldk-node`'s `Bolt11Payment::receive(amount_msat, &Bolt11InvoiceDescription::Hash(sha256(metadata)), expiry_secs)`. Drop into `crates/ehash-mint` alongside the existing Cashu HTTP API.
