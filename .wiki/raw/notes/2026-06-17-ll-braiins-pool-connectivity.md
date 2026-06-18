---
title: "Lessons Learned: Braiins pool connectivity & key format unification"
type: lessons-learned
source: session
date: 2026-06-17
tags: [lessons-learned, braiins, pool-mining, user-identity, base58check, key-format]
lesson_count: 2
category: notes
confidence: high
summary: "Two lessons from connecting to Braiins in PoolMining mode: wrong user_identity caused 15s timeout disconnect, and authority key format divergence between mint and JDC caused startup panics."
---

# Lessons Learned: Braiins pool connectivity & key format unification

> Extracted from session on 2026-06-17. 2 lessons from the second half of the JDC operator stack debugging (after initial crash chain was resolved).

## Lesson 1: PoolMining OpenExtendedMiningChannel must use the upstream's user_identity

**Category**: gotcha
**Context**: JDC in POOLMINING mode connected to Braiins SV2 (stratum.braiins.com:3333), Noise handshake + SetupConnectionSuccess both passed
**Symptom**: Pool dropped connection exactly 15 seconds after SetupConnectionSuccess with `ChannelErrorReceiver(RecvError)` — no explicit error message from the pool
**Root cause**: The PoolMining code sent `jdc_signature` ("ehash-jdc") as `user_identity` in `OpenExtendedMiningChannel`. Braiins expects a valid account identifier (e.g. "garyray-k.home"). The pool accepted the SV2 setup but rejected the channel open by closing the connection after a timeout.
**Fix**: Changed `pool_mining` startup to use `upstream_entry.user_identity` (from the `[[upstreams]]` config section) instead of `self.config.jdc_signature()`. Falls back to jdc_signature only when upstream user_identity is empty.
**Rule**: In SV2 pool mining, `user_identity` in `OpenExtendedMiningChannel` is the pool's account authentication — it's the equivalent of a Stratum V1 username. Always source it from per-upstream config, never from a global signature field.

## Lesson 2: Authority keys must use a single encoding format across the entire stack

**Category**: pattern
**Context**: Config keys were regenerated as Base58Check (the JDC format) but ehash-mint parsed them as hex
**Symptom**: `panicked at 'Invalid authority public key in config: InvalidPubkey("Invalid hex: Odd number of digits")'` — mint refused to start
**Root cause**: ehash-mint's `authority_public_key_bytes()` only accepted hex. The JDC (via stratum-apps `Secp256k1PublicKey`) only accepts Base58Check. The wizard generates Base58Check. Three different expectations for the same 32-byte key.
**Fix**: Made `authority_public_key_bytes()` and `authority_secret_key_bytes()` in ehash-mint accept BOTH hex and Base58Check — try hex first, fall back to Base58Check decode. Now any format works everywhere.
**Rule**: When multiple binaries in a stack share a config value type (like an authority key), unify the accepted encoding in all parsers — accept the superset. Format wars between your own binaries are pure self-inflicted downtime.
