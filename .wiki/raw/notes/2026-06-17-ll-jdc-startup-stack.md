---
title: "Lessons Learned: JDC startup crash chain & operator stack bootstrap"
type: lessons-learned
source: session
date: 2026-06-17
tags: [lessons-learned, jdc, ehash-mint, ldk, bitcoin-core, ipc, base58, setup-wizard]
lesson_count: 6
category: notes
confidence: high
summary: "Six lessons from diagnosing a crash loop spanning key encoding (hex vs Base58Check), config field mismatches, LDK startup gating, and bitcoin-node IPC socket requirements."
---

# Lessons Learned: JDC startup crash chain & operator stack bootstrap

> Extracted from session on 2026-06-17. 6 lessons covering the full JDC crash-to-running diagnostic arc and the operator stack bootstrap path (bitcoind → ehash-mint → ehash-jdc).

## Lesson 1: SV2 keys are Base58Check, not hex

**Category**: gotcha
**Context**: Setup wizard generating noise keypairs for JDC config
**Symptom**: `Base58 code error: provided string contained invalid character '0' at byte 0`
**Root cause**: `generate_noise_keypair()` encoded keys as hex strings, but the stratum-apps `Secp256k1PublicKey`/`Secp256k1SecretKey` types deserialize via Base58Check (with version prefix for pubkeys: 2-byte LE u16=1 + 32-byte x-only key, then bs58 with checksum).
**Fix**: Changed key generation to output Base58Check. Secret = raw 32 bytes → bs58 with check. Public = [0x01, 0x00] ++ 32-byte xonly → bs58 with check. Updated validation to decode Base58Check instead of checking hex length.
**Rule**: When a config field's serde impl uses `#[serde(into = "String", try_from = "String")]`, always check the `FromStr`/`Display` impl to learn the wire format — it's often NOT the obvious encoding.

## Lesson 2: Ignored TOML fields fail silently with serde defaults

**Category**: gotcha
**Context**: ehash-mint config had `[bitcoin_rpc] url = "http://127.0.0.1:8332"` but the struct has `host`, `port`, `scheme` fields with `#[serde(default)]`
**Symptom**: LDK failed with "Connection refused" on port 18443 (the `default_port()` for regtest)
**Root cause**: `serde(deny_unknown_fields)` was not set on `BitcoinRpcConfig`, so the `url` field was silently ignored and `port` defaulted to 18443. The unit_gen was writing `url = "..."` from the wizard's combined URL field.
**Fix**: Changed unit_gen to parse URL into host/port/scheme fields. Added `cookie_file` support to `BitcoinRpcConfig` with an `auth_credentials()` method that reads the .cookie file at startup.
**Rule**: When a struct uses `#[serde(default)]` on fields, any typo or legacy field name in the config is silently ignored. Config structs that accept user-written TOML should either use `deny_unknown_fields` or log which fields were actually populated vs defaulted.

## Lesson 3: LDK startup must be a hard gate when MintConnectionSetup is required

**Category**: pattern
**Context**: ehash-mint started without LDK (it failed to connect to bitcoind), then accepted JDC connections but never sent MintConnectionSetup
**Symptom**: JDC timed out waiting for MintConnectionSetup, then panicked on `get_txout()` with "coinbase_reward_script must be set when ehash-mint is not configured"
**Root cause**: LDK failure was logged as a warning and continued — the Noise listener ran but silently skipped the `if let Some(ref ldk) = ldk_node` branch. JDC has no coinbase script source without that message.
**Fix**: Changed LDK startup failure from `warn!` + continue to `return Err(Error::Ldk(...))` — the mint refuses to start if it can't provide coinbase scripts.
**Rule**: When a downstream protocol message is required for correct operation (not optional enrichment), the subsystem providing it must hard-fail on startup, not degrade silently. "Warn and continue" is only appropriate when the skipped feature has zero downstream dependencies.

## Lesson 4: bitcoin-node (not bitcoind) creates the IPC socket

**Category**: discovery
**Context**: Enabling Bitcoin Core IPC for the JDC template provider
**Symptom**: `bitcoind -ipcbind=unix` — no error, but no `node.sock` created (bitcoind doesn't support that flag)
**Root cause**: In Bitcoin Core v31 with multiprocess support, the IPC socket is created by the `bitcoin-node` binary, not `bitcoind`. The `bitcoin-node` binary is the multiprocess entry point that spawns sub-processes and exposes the IPC interface.
**Fix**: Changed systemd unit `ExecStart` from `bitcoind` to `bitcoin-node -ipcbind=unix`. Socket appeared at `<datadir>/node.sock`.
**Rule**: Bitcoin Core's multiprocess architecture splits into `bitcoin-node` (IPC-capable, spawns workers) and `bitcoind` (monolithic, no IPC). If you need `node.sock` for template distribution, you must run `bitcoin-node -ipcbind=unix`.

## Lesson 5: BitcoinCoreIpc needs data_dir when datadir is non-default

**Category**: gotcha
**Context**: JDC's `[template_provider_type.BitcoinCoreIpc]` with `network = "mainnet"`
**Symptom**: JDC couldn't find IPC socket (default path resolves to `~/.bitcoin/node.sock` but actual datadir is `~/.local/share/bitcoin`)
**Root cause**: `resolve_ipc_socket_path()` in stratum-apps uses `dirs::home_dir().map(|h| h.join(".bitcoin"))` as the OS default. With a custom datadir, you must set `data_dir` in the config.
**Fix**: Added `data_dir = "/home/ethan/.local/share/bitcoin"` to JDC config. Also added `data_dir` field to the wizard and unit_gen so future configs include it.
**Rule**: Any config that derives file paths from a "data directory" must surface the data_dir as an explicit field — never rely solely on OS-default path heuristics, since non-default datadirs are common in multi-service setups.

## Lesson 6: PoolMining mode requires a rebuilt binary to take effect

**Category**: gotcha
**Context**: JDC configured with `mode = "POOLMINING"` but still trying to connect to JDS
**Symptom**: "Connecting to JD Server at 127.0.0.1:3334" — the FullTemplate code path was running instead of PoolMining
**Root cause**: The deployed ehash-jdc binary was from before the PoolMining code path was implemented. The config string parsed fine but the binary had no matching branch — it fell through to the `else` (FullTemplate) path.
**Fix**: Rebuilt ehash-jdc from the fork workspace (`cd forks/sv2-apps/miner-apps && cargo build --release`) and copied the binary to `target/release/`.
**Rule**: When adding new enum variants to a config-driven dispatch, the binary must be rebuilt and redeployed. A config change alone is insufficient — always check that the binary contains the code for the new mode (e.g., `strings <binary> | grep "expected log message"`).
