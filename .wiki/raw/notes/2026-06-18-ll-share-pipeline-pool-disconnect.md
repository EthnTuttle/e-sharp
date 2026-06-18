---
title: "Lessons Learned: Share Pipeline Break & Pool Disconnect"
type: lessons-learned
source: session
date: 2026-06-18
tags: [lessons-learned, jdc, translator, pool-mining, ehash-sv2, shares]
lesson_count: 5
category: notes
confidence: high
summary: "Traced share submission failure from Translator→JDC→Mint and diagnosed JDC pool disconnect as mode-sync bug"
---

# Lessons Learned: Share Pipeline Break & Pool Disconnect

> Extracted from session on 2026-06-18. 5 lessons covering the ehash share pipeline (Translator→JDC→Mint) and JDC upstream pool connectivity.

## Lesson 1: RegisterChannelPubkey Never Sent

**Category**: discovery
**Context**: Investigating why shares submitted from the Translator never reach the ehash-mint. The JDC logs showed `SubmitSharesExtended` arriving but nothing going to the mint.
**Symptom**: Shares buffered indefinitely in `pending_ehash_shares` with log "Buffered share pending RegisterChannelPubkey"
**Root cause**: The Translator never sends a `RegisterChannelPubkey` extension message (type 0x02, extension 0x0100) to the JDC. The JDC's `ehash_pubkey_store` stays empty, so all shares go to the pending buffer. The JDC receiving side is fully implemented (`downstream/mod.rs:571`, `channel_manager/mod.rs:1145`) — only the sending side in the Translator is missing.
**Fix**: Implement sending `RegisterChannelPubkey` from the Translator after `OpenExtendedMiningChannelSuccess`. Use the Translator's configured hpub (from `user_identity` in upstream config) or the miner's hpub if provided via `mining.authorize`.
**Rule**: When a message protocol has both a sender and receiver implementation, verify both sides exist before assuming the protocol is wired up. Check the boundary between components, not just each component in isolation.

## Lesson 2: JDMode Struct vs Global Atomic Desync

**Category**: gotcha
**Context**: Investigating why JDC drops the Braiins pool connection 15 seconds after successful `SetupConnectionSuccess`.
**Symptom**: `ChannelErrorReceiver(RecvError)` 15 seconds after pool connection, followed by fallback to solo mining.
**Root cause**: In `mod.rs:393`, only the global `set_jd_mode(JdMode::PoolMining)` is called. The `JDMode` struct (an `Arc<AtomicU8>` passed to the ChannelManager) is never updated via `mode.set_pool_mining()`. Since `JDMode::new()` initializes to SoloMining, the ChannelManager's select guard `if !cm.mode.is_solo_mining()` is always false — the upstream message handler arm is permanently disabled. Pool messages pile up unconsumed → Braiins times out → connection drops.
**Fix**: Add `mode.set_pool_mining();` after line 393 in mod.rs.
**Rule**: When there are two parallel mode-tracking mechanisms (global static vs shared struct), always verify both are updated at every transition point. A single missed setter can silently disable entire code paths behind select guards.

## Lesson 3: POOLMINING Mode Still Tries JDS

**Category**: gotcha
**Context**: After the pool connection drops, the JDC retries but always fails because `try_initialize_single` unconditionally calls `JobDeclarator::new()` which TCP-connects to JDS.
**Symptom**: "Attempt N/3 failed" with "Connection refused" on `127.0.0.1:3334` (JDS port) — JDS isn't running because POOLMINING mode doesn't need it.
**Root cause**: `try_initialize_single` (mod.rs:986) doesn't check the mode before creating `JobDeclarator::new()` (line 1013). In POOLMINING mode, the JDS connection should be skipped entirely.
**Fix**: Check mode in `try_initialize_single`; skip `JobDeclarator::new()` when in POOLMINING mode or when `jds_host`/`jds_port` are None.
**Rule**: Retry/reconnection paths must respect the same mode conditions as the initial connection path. "Pool only, no JD" at startup means "pool only, no JD" on retry too.

## Lesson 4: No Periodic Upstream Retry After Solo Fallback

**Category**: discovery
**Context**: Once JDC falls back to solo mining, it never retries the pool even if the pool becomes available again.
**Symptom**: JDC stays in solo mining mode indefinitely after a single pool failure. Only a full restart recovers.
**Root cause**: The main select loop (mod.rs:575) only has three arms: `cancellation_token`, `fallback_token`, and `ctrl_c`. The `fallback_token` only fires when an active upstream disconnects. In solo mode there's no upstream, so the token never fires — no reconnection attempt is ever made.
**Fix**: Add a periodic timer arm (e.g., 60s) to the select loop that attempts upstream reconnection when in solo mode.
**Rule**: Any system that can fall back to a degraded mode must have a mechanism to attempt recovery. A fallback without a retry path is a one-way trap.

## Lesson 5: Translator hpub is in upstream user_identity

**Category**: discovery
**Context**: Looking for where the Translator's hpub is configured to send in `RegisterChannelPubkey`.
**Symptom**: N/A
**Root cause**: N/A
**Fix**: N/A
**Rule**: The running Translator config at `/home/radio/.local/share/ehash-translator/tproxy-config.toml` has `user_identity = "hpub1q..."` in the `[[upstreams]]` section. This is the source of truth for the Translator's hpub — no new config field needed; parse it from the existing upstream user_identity.
