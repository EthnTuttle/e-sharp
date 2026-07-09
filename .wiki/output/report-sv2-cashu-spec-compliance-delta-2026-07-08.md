---
title: "SV2 & Cashu Spec Compliance Delta (2026-07-08)"
type: report
format: report
sources:
  - wiki/concepts/cashu-nut-compliance-checklist.md
  - wiki/references/cashu-nut-specification-reference.md
  - output/spec-ehash-protocol-2026-06-21.md
  - output/spec-sv2-apps-fork-rewrite-2026-06-04.md
generated: 2026-07-08
---

# SV2 & Cashu Spec Compliance Delta (2026-07-08)

> Delta from baseline documentation: Cashu NUT compliance checklist (2026-06-05) and ehash protocol spec (2026-06-21). This report identifies what has changed in the codebase since those documents, confirming existing deviations, documenting new ones, and noting any that were resolved.

---

## 1. Cashu Deviations — Confirmed (Unchanged)

These deviations were documented in the baseline and remain present in the current codebase.

| ID | Deviation | Spec Reference | Code Evidence |
|----|-----------|---------------|---------------|
| **C1** | Custom "NUT-28" (quote lookup by pubkey) | Official NUT-28 is P2BK (Pay-to-BIP-340-Key) — completely unrelated | `crates/ehash-mint/src/http/nut28.rs` — `POST /v1/mint/quote/ehash/pubkey` with BIP340 Schnorr sig verification |
| **C2** | Pre-paid quote lifecycle | NUT-04 specifies UNPAID → PAID → ISSUED; ehash skips UNPAID | `forks/cdk/` commit `39f60d83` — "skip payment check for pre-paid quotes regardless of method" |
| **C3** | Custom payment method `"ehash"` | NUT-04/05 define `bolt11` and `bolt12`; ehash is non-standard | `crates/ehash-mint/src/mint/cdk_mint.rs:32` — `EHASH_PAYMENT_METHOD = "ehash"` |
| **C4** | Multiple active keysets per unit | NUT-02: "maintain at least one active keyset"; CDK default is ONE active per unit | `forks/cdk/` commit `20317e5f` — `activate_keyset()` method sets `active=TRUE` without deactivating others |
| **C5** | No DLEQ verification on wallet side | NUT-12: wallets SHOULD verify DLEQ proofs | `crates/ehash-forge/src/wallet_task.rs:1316` — `dleq: None`; `crates/ehash-cli/src/send.rs:176` — `dleq: None` |
| **C6** | Zero input fees (input_fee_ppk = 0) | NUT-02 allows this but it means no spam protection via fees | `crates/ehash-mint/src/mint/cdk_mint.rs:108` — `input_fee_ppk: 0` |
| **C7** | Custom currency unit "ehash" | Cashu standard units: sat, msat, usd, eur | `crates/ehash-mint/src/mint/cdk_mint.rs:37` — `CurrencyUnit::Custom("ehash".to_string())` |

**Risk assessment**: None of C1-C7 violate the Cashu spec — they use CDK's built-in extension mechanisms (`PaymentMethod::Custom`, `CurrencyUnit::Custom`). However, a standard Cashu wallet would not be able to interact with ehash-mint without custom integration.

---

## 2. Cashu Deviations — NEW (Since 2026-06-21)

| ID | Deviation | Spec Requirement | Code Evidence | Severity |
|----|-----------|-----------------|---------------|----------|
| **C8** | Non-HTTP Cashu transport (Iroh RPC) with non-compliant error format | NUT-00: errors as HTTP 400 with `{"detail": str, "code": int}` | `crates/ehash-mint/src/iroh_rpc.rs:421-423` — errors as `{"error": "..."}` (no `detail`/`code` fields, no HTTP status code) | Medium |
| **C9** | Epoch-batched quote creation (30s delay) | NUT-04: quote should exist immediately after payment | `crates/ehash-mint/src/mint/epoch.rs:4` — "batches all above-floor shares per-miner into 30s epochs"; `lib.rs:565` — `batch_create_quotes(flushes)` | Low |
| **C10** | No NUT-06 `/v1/info` over Iroh transport | NUT-06: wallets MUST be able to discover mint capabilities | `crates/ehash-mint/src/iroh_rpc.rs` — no `get_info` method in the RPC dispatch (checked: absent from the match block at line 835) | Medium |
| **C11** | `MintInput::Single` only on Iroh (no NUT-29 batch) | NUT-29: `POST /v1/mint/{method}/batch` for atomic batch minting | `crates/ehash-mint/src/iroh_rpc.rs:777` — hardcoded `MintInput::Single(req)` | Low |

**C8 detail**: The Iroh RPC exposes `get_keysets`, `get_keys`, `get_keyset_keys`, `mint_tokens`, `swap`, `get_mint_quote`, `create_melt_quote`, `execute_melt` — essentially the full Cashu API surface. However:
- Error responses use `{"error": "human-readable string"}` instead of the spec-mandated `{"detail": str, "code": int}` format
- No HTTP status codes exist on a JSON-newline-over-QUIC transport
- A standard Cashu wallet library expecting HTTP semantics would fail

**C9 detail**: Standard NUT-04 flow assumes a quote exists as soon as payment arrives. ehash's epoch batching means up to 30 seconds can elapse between share submission and quote availability. The wallet must poll. Block-found events flush immediately (bypass epoch timer), so the most important quotes are not delayed.

**C10 detail**: The HTTP path serves `/v1/info` via cdk-axum's `create_mint_router`. But Iroh-only clients (ehash-forge, mobile) cannot discover supported NUTs, methods, or `motd` without falling back to HTTP.

---

## 3. Cashu Deviations — Strengthened

| ID | Change | Detail |
|----|--------|--------|
| **C4** | Multi-keyset now has dedicated CDK fork method | Previously achieved via workarounds; now `activate_keyset` (`20317e5f`) explicitly sets `active=TRUE` at the DB layer without triggering `rotate_keyset` deactivation logic. More robust but deeper fork divergence. |

---

## 4. SV2 Deviations — Confirmed (Unchanged)

| ID | Deviation | Spec Status | Code Evidence |
|----|-----------|-------------|---------------|
| **S1** | Extension type `0x0100` with 5 custom messages | Spec-compliant use of SV2 extension mechanism | `crates/ehash-sv2/src/messages.rs:25` — `EHASH_EXTENSION_TYPE: u16 = 0x0100` |
| **S2** | Fork removes PayoutMode/JDS concepts | Custom architectural choice | `forks/sv2-apps/` — PayoutMode config field absent |
| **S3** | Developer mode (skip PoW validation) | Non-spec feature (feature-gated, not default) | `forks/sv2-apps/pool-apps/pool/src/lib/config.rs:67` — `#[cfg(feature = "developer_mode")]` |
| **S4** | Double encryption on Iroh SV2 path (Noise NX inside QUIC TLS 1.3) | Not a violation — provides more security than spec requires | `crates/ehash-mint/src/iroh_rpc.rs:858` — `Responder::from_authority_kp()` inside QUIC connection |
| **S5** | Custom reconnection/buffering (10K reports, exponential backoff, file fallback) | SV2 spec is silent on these behaviors | `forks/sv2-apps/miner-apps/jd-client/src/lib/ehash_mint/mod.rs` |

---

## 5. SV2 Deviations — NEW (Since 2026-06-21)

| ID | Deviation | Spec Context | Code Evidence | Severity |
|----|-----------|-------------|---------------|----------|
| **S6** | `PoolJob` variant in `JobOrigin` enum | Spec defines jobs from template provider or JDS; PoolJob is a third source for proxy-mode share validation | `forks/stratum/` commit `6335bf59` — "add PoolJob support for share validation in proxy mode"; adds `ExtendedJob::from_pool_job()` | Low |
| **S7** | BIP320 GP bits masking in SV1 mining.notify | SV1 (not SV2) — masks bits 13-28 from block version to prevent miners from inadvertently signaling | `forks/stratum/` commit `8117512a` — clears `0x1FFFE000` from version in SV1 mining.notify | None (correct) |

**S6 detail**: The SV2 spec's Job Declaration Protocol defines two job sources: (1) template from Template Provider, (2) custom job via DeclareMiningJob. ehash's `PoolJob` is a third variant used when JDC operates in proxy mode (relaying upstream pool jobs to downstream miners). The channel manager uses it for local share validation without needing template or declaration flows. This is an extension beyond the spec but does not modify any wire messages — it's internal bookkeeping.

**S7 detail**: This is actually a **compliance fix**, not a deviation. BIP320 specifies that bits 13-28 are reserved for miners' version rolling. The pool/translator sending pre-set bits in these positions would confuse ASICs that expect to roll them. Masking is correct behavior per BIP320.

---

## 6. Security Model — Iroh Transport Change

### What Happened (commit `5823f54`)

The "Iroh-only mint connection across the stack" commit changed the **wallet** (ehash-forge) to exclusively use Iroh RPC for mint communication, removing HTTP as a transport option for forge/mobile clients.

### What Did NOT Change

- **JDC-to-mint SV2 channel**: Still uses TCP + Noise NX (verified: `crates/ehash-mint/src/sv2/noise_listener.rs` is active and unchanged)
- **HTTP API**: Still served (cdk-axum router on the configured port) for standard Cashu wallet compatibility
- **Wire protocol messages**: Unchanged (5 messages, same binary format)

### Transport Security Matrix (Current State)

| Path | Transport | Encryption | Authentication |
|------|-----------|-----------|----------------|
| JDC → Mint (TCP) | TCP | Noise NX (SV2 spec) | Authority keypair certificate |
| JDC → Mint (Iroh) | QUIC TLS 1.3 | Noise NX inside QUIC | Authority keypair + Iroh NodeId |
| Forge/Mobile → Mint | QUIC TLS 1.3 | TLS only (no Noise) | Iroh NodeId (Ed25519) |
| Any HTTP client → Mint | TCP | None (plaintext HTTP) | None |

### Assessment

The Iroh-only change **improves** the wallet security model:
- QUIC TLS 1.3 is mandatory (no plaintext option)
- Iroh NodeId provides cryptographic peer authentication (was missing on HTTP)
- NAT traversal via relay means no exposed ports

**Risk**: The HTTP API remains active and unencrypted. Any Cashu operations over HTTP have no transport security. This is standard for local-network Cashu mints but would be a concern if exposed to the internet.

---

## 7. CDK v0.17.2 Upgrade — Gap Analysis

CDK v0.17.2 (rebased into the fork) includes:

| CDK Feature | ehash Status | Action Needed |
|-------------|-------------|---------------|
| NUT-27 (Nostr mint backup) FFI bindings | Not used | None — wallet-side feature, not relevant to mining mint |
| NUT-29 (Batch mint) support | Partially exposed — HTTP via cdk-axum auto-routes it; Iroh uses `MintInput::Single` only | Consider adding `MintInput::Batch` support to Iroh RPC |
| Custom mint quote `extra_json` surfacing | Used — `crates/ehash-mint/src/mint/cdk_mint.rs:354` stores `batch_size` and `block_found` | Aligned |
| Token handling for proofs from inactive keysets | Used automatically (CDK core) | Aligned |
| Android/iOS native library improvements | Used via mobile client | Aligned |

**Key gap**: NUT-29 batch minting is available on HTTP (cdk-axum routes it automatically) but not on Iroh RPC. Since forge/mobile are Iroh-only, they cannot use batch minting. This is a functional asymmetry between transport paths.

---

## 8. Summary of Compliance Posture

### Cashu Protocol

ehash-mint is **spec-compatible via extension mechanisms** for all deviations. No NUT requirements are violated — the custom payment method, custom unit, and multi-keyset behavior all use CDK's designed extension points. The Iroh RPC transport (C8, C10, C11) is the primary area where spec assumptions (HTTP transport, HTTP error codes, NUT-06 discovery) break down.

**Biggest risk**: A standard Cashu wallet cannot discover or interact with ehash-mint over Iroh. This is acceptable because ehash wallets are purpose-built, but it means ehash tokens are not portable to generic Cashu wallets without the HTTP fallback path.

### SV2 Protocol

ehash uses the SV2 extension mechanism correctly (S1). Fork-specific features (S2, S3, S6) are architectural decisions that don't modify the wire protocol. The BIP320 fix (S7) is actually a compliance improvement. Double encryption (S4) exceeds spec requirements.

**No SV2 wire protocol violations exist.** All custom behavior is carried over the designated extension channel (`0x0100`).

---

## Inventory Candidates

The following could become tracked items if ongoing monitoring is desired:

| Type | Item | Shape |
|------|------|-------|
| watch | NUT-29 batch support on Iroh transport | `status: gap`, `priority: low`, `area: cashu-iroh` |
| watch | NUT-06 info over Iroh RPC | `status: gap`, `priority: medium`, `area: cashu-iroh` |
| watch | Iroh error format alignment with NUT-00 | `status: gap`, `priority: medium`, `area: cashu-iroh` |

Would you like these created as inventory records?
