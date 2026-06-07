---
title: "Cashu NUT Compliance Pitfalls: Known Issues and Implementation Gotchas"
source: https://github.com/cashubtc/nuts/issues + https://github.com/cashubtc/cdk/issues + https://github.com/cashubtc/cashu/issues
type: article
tags: [cashu, NUT, compliance, bugs, pitfalls, security, implementation]
created: 2026-06-05
summary: "Documented spec ambiguities, real implementation bugs, and common compliance pitfalls from GitHub issues across cashubtc/nuts, cashubtc/cdk, and cashubtc/cashu (Nutshell). Ranked by severity."
confidence: high
---

# Cashu NUT Compliance Pitfalls

Source: GitHub issues analysis across cashubtc/nuts, cashubtc/cdk, cashubtc/cashu (2026-06-05)

## Critical Pitfalls (Ranked by Danger)

### 1. Blind Signature Ordering Not Guaranteed by Spec

**Problem**: When a wallet checks a completed melt quote via GET, the `change` field returned BlindSignatures without ORDER BY, causing wrong denomination-to-B_ pairings. After saga recovery (mint crash/restart), even POST response could have wrong pairings.

**Impact**: Corrupted tokens — wallet reconstructs wrong amounts, fund loss.

**Source**: CDK Issue #1933, Nutshell PR #991

**Fix**: Database queries for BlindSignatures MUST use ORDER BY to match positional correspondence with the request.

### 2. Secret Serialization is Non-Canonical (OPEN)

**Problem**: The `proof.secret` JSON for P2PK/HTLC has no canonical serialization requirement. Different implementations produce different JSON (key ordering, whitespace). Since signatures are computed over the serialized secret string, deserialization + reserialization breaks signature verification.

**Impact**: Cross-implementation P2PK tokens fail verification.

**Source**: cashubtc/nuts Issue #278

**Proposed fix**: RFC 8785 canonical JSON encoding. Workaround: never deserialize+reserialize a secret — treat it as an opaque string for signature purposes.

### 3. Keyset ID V2 Derivation Has Conditional Fields

**Problem**: Including fee/expiry at zero vs omitting them entirely produces different IDs. Lowercase enforcement mandatory.

**Impact**: Keyset ID mismatch → tokens rejected across implementations.

**Source**: cashubtc/nuts PR #182

**Rule**: Zero/null `input_fee_ppk` and `final_expiry` MUST be excluded from preimage (not included as "0"). All hex MUST be lowercase.

### 4. Proof State Machine Needs Explicit Rollback

**Problem**: When a melt fails (e.g., exceeding proof limit), proofs marked "pending" were never reverted to "unspent," making them permanently inaccessible.

**Impact**: Permanent fund loss — proofs stuck in pending forever.

**Source**: CDK Issue #1180

**Fix**: Implement explicit rollback semantics: melt failure → revert all pending proofs to unspent atomically.

### 5. NUT-13 Restore Requires Dual Derivation for v01 Keysets

**Problem**: The spec requires that restore for `01` keysets tries BOTH BIP32 legacy AND HMAC-SHA256 derivations per counter (old wallets may have used legacy derivation on v01 keysets). CDK only used HMAC-SHA256.

**Impact**: Incomplete restores → lost funds for wallets that used legacy derivation.

**Source**: CDK Issue #1751

**Fix**: Try both derivation methods during restore for v01 keysets.

### 6. Hex String Normalization

**Problem**: String comparison of hex signatures allowed same signature in uppercase and lowercase to pass deduplication checks, enabling multi-sig bypass.

**Impact**: Security vulnerability — Alice submits her signature twice with different casing to satisfy 2-of-2 multisig.

**Source**: Nutshell Issue #921

**Fix**: All hex comparisons MUST normalize to lowercase before comparison. Apply to: signature dedup, keyset ID comparison, token parsing.

### 7. Fee Accounting Must Track Per-Unit-Per-Keyset

**Problem**: Spending fiat ecash incremented fee counters on the active sat keyset instead of the correct unit keyset.

**Impact**: Corrupted mint economics — wrong fee revenue attribution.

**Source**: Nutshell Issue #779

**Fix**: Fee accounting segregated by unit AND keyset.

## Spec Ambiguities (Open Issues)

### NUT-14 HTLC Locktime Semantics (Resolved)

**Problem**: Ambiguous whether preimage holder can ALWAYS spend (even after locktime) or only before locktime expires.

**Resolution**: PR #315 clarified: receiver path (preimage + signature) is ALWAYS available regardless of locktime. Locktime only enables the refund path.

### NUT-17 WebSocket proof_state Placement (OPEN, Breaking)

**Problem**: proof_state subscription command nested inside bolt11 method config but it's actually method-agnostic. Restructuring would break `/v1/info` response schema.

**Source**: cashubtc/nuts Issue #284

### NUT-05 Fee Reserve Opaqueness (OPEN)

**Problem**: Mints don't communicate their fee calculation parameters, making it impossible for wallets to predict melt fee reserves without trial-and-error.

**Source**: cashubtc/nuts Issue #257

### JSON Large Integer Encoding (OPEN)

**Problem**: JSON has no native 64-bit integer type. Values > 2^53-1 MUST be encoded as decimal strings. Many JSON parsers silently lose precision.

**Source**: cashubtc/nuts PR #343

## Recent Breaking Changes

### NUT-20 Message Signing (May 2026)

Legacy: `quote || B_0 || ... || B_n` — didn't commit output amounts, ambiguous boundaries.
New: Domain-separated, length-framed, amount-committing `msg_to_sign`.

### NUT-04 UUIDv7 Quote IDs

Quote identifiers must now be UUIDv7 (timestamp-ordered), no longer arbitrary strings.

### NUT-11 SIG_ALL Extended Message

Now includes `secret + C` for each input AND `keyset_id + amount + B_` for each output. Previous versions committed less data (malleability risk).

### NUT-12 DLEQ Hash Proposed Rewrite (Issue #369)

Current hex-encoding pipeline is "operationally fragile." Proposed switch to raw binary with domain tag (BIP-340 style). Would break all existing DLEQ proofs.

## Duplicate Blinding Factor Exploitation

**Problem**: If wallet reuses secret/blinding factor (counter not incrementing), mint spends input ecash but fails to store new promises due to DB uniqueness constraint → lost funds.

**Source**: Nutshell Issue #381

**Mint defense**: Return existing BlindSignature if BlindedMessage already exists in DB (idempotent behavior), rather than failing.
