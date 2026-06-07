---
title: "lnurl-rs — Rust LNURL protocol types (docs.rs)"
source: "https://docs.rs/lnurl-rs/latest/lnurl/"
type: repos
ingested: 2026-05-28
tags: [rust, lnurl-rs, payresponse, lightning-address, crate]
summary: "Official Rust crate for LNURL protocol types. PayResponse, metadata_hash(), LnURLPayInvoice — the exact wire-format structs e# needs to serialize from axum handlers."
credibility: high
---

# lnurl-rs — Rust LNURL crate

Official crate docs. Eliminates hand-rolling the LUD-06/LUD-16 JSON.

## Key findings

- **Modules**: `api`, `pay`, `withdraw`, `channel`, `lightning_address`, `lnurl`; plus `async`/`blocking` HTTP clients.
- **`PayResponse`** — the exact struct to serialize for `.well-known/lnurlp/{name}`:
  ```rust
  pub struct PayResponse {
      callback: String,
      max_sendable: u64,         // msat
      min_sendable: u64,         // msat
      tag: Tag,                  // "payRequest"
      metadata: String,          // raw JSON string (exact bytes hashed)
      comment_allowed: Option<u32>,
      allows_nostr: Option<bool>,
      nostr_pubkey: Option<XOnlyPublicKey>,
  }
  ```
- **Helpers**: `metadata_json()` and **`metadata_hash() -> [u8; 32]`** — the latter is exactly the description_hash to pass into ldk-node. Guaranteed consistency between served JSON and hashed metadata.
- **`LnURLPayInvoice`** is the callback response type (contains `pr` and `successAction`).
- Other types in `pay`: `AesParams`, `SuccessActionParams`, `SuccessAction` enum.
- Crate is positioned mostly as a **client** (`AsyncClient` via reqwest, `BlockingClient` via ureq), but `PayResponse` is `Serialize`-able and is the right server-side response struct — `lnurl-server` confirms the usage pattern.

## Relevance to e#

Use this crate directly in `ehash-mint` for type-safe LNURL JSON. `PayResponse::metadata_hash()` is the canonical source for the description_hash that must be passed to `ldk-node`'s invoice receive call — avoids the off-by-one-byte hashing risk that breaks LUD-06 compliance.
