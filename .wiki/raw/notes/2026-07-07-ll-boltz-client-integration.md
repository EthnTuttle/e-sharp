---
title: "Lessons Learned: boltz-client integration into ehash-mint"
type: lessons-learned
source: session
date: 2026-07-07
tags: [lessons-learned, boltz, dependency-management, cargo, lightning, axum, egui]
lesson_count: 4
category: notes
confidence: high
summary: "Dependency version conflicts for boltz-client (lightning crate), boltz-client API surface (private types, field mismatches), and idiomatic axum route wiring for new service modules"
---

# Lessons Learned: boltz-client integration into ehash-mint

> Extracted from session on 2026-07-07. 4 lessons covering boltz-client crate integration, Cargo dependency resolution for pre-1.0 crates, and boltz-client API surface differences from documentation.

## Lesson 1: Pre-1.0 crate version pinning in Cargo.lock blocks compatible upgrades

**Category**: gotcha
**Context**: Adding `boltz-client v0.4.1` (requires `lightning ^0.2.2`) to ehash-mint, which transitively depends on CDK fork (declares `lightning = "0.2.0"`)
**Symptom**: `failed to select a version for lightning` — Cargo resolves `"0.2.0"` as `>=0.2.0, <0.3.0` for 0.x crates (semver: minor=major for 0.x), but the lockfile pins `lightning v0.2.0` exactly.
**Root cause**: When a workspace `Cargo.lock` pins a specific patch version of a pre-1.0 crate, adding a new dep that requires a higher patch of the same 0.x series fails even though Cargo's semver compatibility permits it. The lockfile entry trumps the compatibility range until explicitly updated.
**Fix**: `cargo update lightning@0.2.0 --precise 0.2.4` forces the lockfile to a version satisfying both `^0.2.0` and `^0.2.2`.
**Rule**: When a new dependency conflicts on a pre-1.0 crate that should be semver-compatible, use `cargo update <pkg>@<old> --precise <new>` to bump the lockfile pin. Don't modify upstream Cargo.toml specs.

## Lesson 2: boltz-client's `Preimage` lives in `util::secrets`, not `swaps::boltz`

**Category**: discovery
**Context**: Importing `Preimage` for reverse swap preimage generation
**Symptom**: `error[E0603]: struct Preimage is private` when using `boltz_client::swaps::boltz::Preimage`
**Root cause**: The `Preimage` struct is defined and public in `boltz_client::util::secrets::Preimage`. The `swaps::boltz` module uses it internally but doesn't re-export it. The `lib.rs` re-exports swaps types (`BtcSwapScript`, `BtcSwapTx`, `boltz`, `fees`) but not `Preimage`.
**Fix**: Import as `boltz_client::util::secrets::Preimage`
**Rule**: For boltz-client (SatoshiPortal/boltz-rust), check `src/lib.rs` re-exports first, then look in `util/secrets.rs` for key material types and `swaps/boltz.rs` for API request/response types. The crate's public module structure (`util`, `swaps`, `network`, `error`) is the truth, not what the README implies.

## Lesson 3: boltz-client API methods have inconsistent ownership patterns

**Category**: gotcha
**Context**: Calling `post_reverse_req` and `post_swap_req` on `BoltzApiClientV2`
**Symptom**: Type errors: `post_reverse_req` takes `CreateReverseRequest` by value, `post_swap_req` takes `&CreateSubmarineRequest` by reference. Also `CreateSubmarineResponse.timeout_block_height` is `u64` but `CreateReverseResponse.timeout_block_height` is `u32`. `CreateSubmarineResponse.bip21` is `String` (not Optional).
**Root cause**: The crate grew organically across swap types. Response struct field types aren't consistent across swap types.
**Fix**: Don't type-annotate response variables (let inference handle it). Cast `timeout_block_height` as needed. Wrap non-optional fields in `Some()` when your internal type expects `Option`.
**Rule**: When integrating boltz-client, never copy response type annotations from one swap type to another — the fields have different types. Let rustc infer and adapt at each call site.

## Lesson 4: bitcoin::PublicKey vs secp256k1::PublicKey in boltz-client API

**Category**: gotcha
**Context**: Setting `claim_public_key` on `CreateReverseRequest`
**Symptom**: Type mismatch — `Keypair::public_key()` returns `secp256k1::PublicKey` but boltz-client's request structs use `bitcoin::PublicKey`
**Root cause**: `bitcoin::PublicKey` is a wrapper around `secp256k1::PublicKey` with a `compressed` flag. boltz-client imports `use bitcoin::PublicKey` for its API types. Conversion requires `PublicKey::new(secp_key)` (defaults to compressed=true).
**Fix**: `let claim_public_key = boltz_client::bitcoin::PublicKey::new(keys.public_key());`
**Rule**: boltz-client uses `bitcoin::PublicKey` (not raw `secp256k1::PublicKey`) for all request/response public key fields. Always wrap with `PublicKey::new()` when constructing from a `Keypair`.
