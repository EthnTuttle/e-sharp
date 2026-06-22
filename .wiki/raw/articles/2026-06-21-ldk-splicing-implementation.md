---
title: "LDK Splicing: Implementation Status, API, and Interop (v0.2→v0.3)"
source: https://github.com/lightningdevkit/rust-lightning/issues/4284
type: article
tags: [ldk, splicing, rust-lightning, ldk-node, api, interop]
date: 2026-06-21
confidence: high
summary: "Splicing shipped in LDK v0.2 (Nov 2025) with splice_in/splice_out in LDK Node v0.7.0. Quiescence integrated, RBF in progress. Interop with CLN/Eclair not yet passing tests. Active hardening for v0.3."
---

# LDK Splicing Implementation

## Timeline

| Date | Milestone | PR/Version |
|------|-----------|-----------|
| v0.0.124 | Wire messages for splicing | Groundwork |
| v0.1 | `EcdsaChannelSigner::sign_splicing_funding_input` | Signer support |
| Aug 20, 2025 | Quiescence simplified and prepared for splice | PR #4007 |
| Aug 25, 2025 | Splice-out support | PR #3979 |
| Aug 29, 2025 | Splicing integrated with quiescence pipeline | PR #4019 |
| Nov 2025 | **Splicing shipped in LDK v0.2** | Release |
| Dec 3, 2025 | `splice_in()`/`splice_out()` in LDK Node v0.7.0 | PR #677 |
| Feb 6, 2026 | Switched from `SplicePrototype` to production feature bit | PR #4387 |
| Mar 2026 | RBF of splice funding transactions | PR #4427 |
| Apr 21, 2026 | FundingContributionBuilder API (v0.3) | PR #4516 |
| Jun 2026 | Bug fixes (splice_locked, fuzz, reestablishment) | PRs #4654, #4655, #4648 |

## Low-Level API (rust-lightning)

```rust
pub fn splice_channel(
    &self,
    channel_id: &ChannelId,
    counterparty_node_id: &PublicKey,
    contribution: SpliceContribution,
    funding_feerate_per_kw: u32,
    locktime: Option<u32>,
) -> Result<(), APIError>
```

### Events

- `Event::SplicePending` — funding tx broadcast, awaiting confirmation
- `Event::FundingTransactionReadyForSigning` — requires calling `funding_transaction_signed`
- `Event::SpliceFailed` — negotiation failure, inputs can be reused
- `Event::ChannelReady` — both parties locked the splice

### Configuration

- `UserConfig::reject_inbound_splices` — gates acceptance of splice requests from peers

## High-Level API (LDK Node v0.7.0)

```rust
pub fn splice_in(
    &self,
    user_channel_id: &UserChannelId,
    counterparty_node_id: PublicKey,
    splice_amount_sats: u64,
) -> Result<(), Error>

pub fn splice_out(
    &self,
    user_channel_id: &UserChannelId,
    counterparty_node_id: PublicKey,
    address: &Address,
    splice_amount_sats: u64,
) -> Result<(), Error>
```

Marked as **experimental**. Known limitation: splice txs may be misclassified in payment store.

## Tracking Issue (#4284)

Opened December 12, 2025 (post-launch) to track v0.3 completion:
- ~80% of subtasks have merged PRs
- Remaining: 0-conf tracking for past funding scopes, dual-funding integration, TODO cleanup
- Categories: Core splice features, RBF support (8 subtasks), cancellation, async signing
- Assigned to jkczyz and wpaulino

## Interop Status

| Peer | Status | Blocker |
|------|--------|---------|
| CLN | Test harness exists (PR #839, Apr 2026) | Splice test not passing; CLN Docker image issue |
| Eclair | Test `#[ignore]` | Eclair uses custom feature bit 154 instead of standard 62/63 |
| LND | N/A | LND does not support splicing |

Changelog claim: "expected to be compatible with Eclair and future versions of CLN" — but in practice, tests are disabled pending upstream fixes.

## v0.3 Development (Active, 2026)

Recent merged PRs (all hardening):
- #4654 — `splice_locked` + `channel_reestablish` bug fixes (Jun 10, 2026)
- #4655 — Splice fixes for fuzz target (Jun 12, 2026)
- #4648 — Don't validate splice if updates pending (Jun 1, 2026)
- #4624 — Locked splice bug fixes during reestablishment (May 21, 2026)
- #4615 — Enforce min_funding_satoshis after splices (May 17, 2026)
- #4577 — Fix stale pre-splice announcement_signatures (Apr 28, 2026)

## Open Work in LDK Node

- Issue #888: RBF support for splice transactions
- Issue #763: LSPS2 integration with splicing

## Downgrade Warning

> "Once a channel has been spliced, LDK can no longer be downgraded"

## Relevance to e# / cdk-ldk-node

LDK Node v0.7.0 is in the dependency chain (cdk-ldk-node → ldk-node → rust-lightning). Splice APIs are available but:
1. cdk-ldk-node doesn't expose them yet (same gap pattern as LSPS)
2. Interop not confirmed with CLN/Eclair peers in practice
3. Still "experimental" in LDK Node
4. LSPS2 + splice integration not yet implemented

For a single-channel-per-user model (Phoenix-style), splicing would enable:
- Dynamic channel resizing without close/reopen
- Splice-in when inbound capacity exhausted
- Splice-out for on-chain withdrawals
- Future: on-the-fly funding (BLIP36-equivalent, tracked in #763)
