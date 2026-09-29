---
title: "Who Will Run the Mints?"
description: "A primer on running an ehash mint — issuing ecash to miners for their work."
slug: setup
sidebar_position: 1
---

# Who Will Run the Mints?

> **Audience: Operators.** This guide is for people running the ehash stack (mint, JDC, translator). If you are a miner looking to earn and redeem tokens, see the [User Guide](user-guide.md) instead — your tools are `ehash-forge` (desktop) and the mobile app.

A primer on setting up ehash for yourself.

> **Alpha software warning.** ehash is in alpha. Production use is not recommended; you may lose funds. Test on regtest or signet first, and treat any ehash you issue today as experimental.

## Table of Contents

- [What is ehash?](#what-is-ehash)
- [Why run your own mint?](#why-run-your-own-mint)
- [Architecture](#architecture)
  - [Components](#components)
  - [Pool mining mode](#pool-mining-mode)
  - [Solo mining mode](#solo-mining-mode)
  - [How shares become tokens](#how-shares-become-tokens)
- [Prerequisites](#prerequisites)
- [Quick start (dev environment)](#quick-start-dev-environment)
- [Production configuration](#production-configuration)
  - [Generating Noise keys](#generating-noise-keys)
  - [`ehash-mint.toml`](#ehash-minttoml)
  - [JDC configuration](#jdc-configuration)
- [The `ehash` CLI wallet](#the-ehash-cli-wallet)
- [Operating your mint](#operating-your-mint)
- [Troubleshooting](#troubleshooting)
- [Going further](#going-further)

---

## What is ehash?

ehash is a system that issues [ecash](https://cashu.space/) tokens (via the [Cashu](https://cashu.tech/) protocol) to miners in exchange for their work. Think of it as a loyalty‑points system where the points are real money — cryptographic bearer tokens that can later be redeemed for satoshis over the Lightning Network.

Miners submit *shares* (proof of work) over Stratum V2. A "Job Declarator Client" (JDC) sitting in front of your mint forwards each share to the mint as an `Sv2` `ShareReport`, and the mint mints ehash tokens proportional to the share's difficulty. Over time miners accumulate tokens, and when payouts unlock — either because a block was found and matured, or because Lightning liquidity arrived at the mint — they *melt* their tokens to pay a Lightning invoice.

The mint never custodies miners' tokens (Cashu proofs live in the miners' wallets) and never sees plaintext sats from upstream pools — it only sees `ShareReport`s and either coinbase confirmations or its own LDK Lightning balance.

### Why run your own mint?

1. **No intermediary.** You become the bank. Miners redeem directly with you.
2. **Custom reward structures.** You set the ehash:sat ratio, the block bonus, and the melt window.
3. **Lightning‑native payouts.** Miners melt to BOLT11 invoices, settled instantly via the mint's LDK node.
4. **Bearer privacy.** Cashu tokens are blinded ecash — the mint cannot link a miner's payout to their hashrate contribution.

---

## Architecture

Before configuring, it helps to understand the moving parts. The full system design is in [`docs/architecture.md`](https://github.com/PioneerHash/e-sharp/blob/master/docs/architecture.md); this section is the operator‑level summary.

### Components

| Component         | Binary             | Purpose                                                                        |
| ----------------- | ------------------ | ------------------------------------------------------------------------------ |
| **bitcoin-node**  | `bitcoin-node`     | Bitcoin Core (multiprocess). Chain, RPC, mempool. Required.                    |
| **ehash-mint**    | `ehash-mint`       | The main daemon. Receives `ShareReport`s, issues Cashu tokens, drives keysets. |
| **ehash-jdc**     | `ehash-jdc`        | Job Declarator Client. Talks Stratum V2 upstream; reports shares to the mint.  |
| **ehash-translator** | `ehash-translator` | Translates Stratum V1 miners to V2 so the JDC can see them.                 |
| **Pool** *(opt.)* | any SV2 pool       | Upstream Stratum V2 pool. Vanilla — no ehash patches needed.                   |
| **sv2-tp** *(opt.)* | `bitcoin-node` (IPC) | Bitcoin Core's Sv2 Template Provider. Used in solo‑mining fallback mode.     |
| **LDK node**      | embedded           | Lightning node compiled into `ehash-mint` for melt payouts and BOLT12 inbound.|

The JDC and the mint speak a small set of [Sv2 extension messages](https://github.com/PioneerHash/e-sharp/blob/master/specs/sv2-messages.md) over an authenticated Noise channel:

| Code | Name                    | Direction   | Purpose                                                       |
| ---- | ----------------------- | ----------- | ------------------------------------------------------------- |
| 0x00 | `ShareReport`           | JDC → Mint  | Regular share submission (73 bytes)                           |
| 0x01 | `BlockFoundReport`      | JDC → Mint  | Share that meets network difficulty (solo only)               |
| 0x02 | `RegisterChannelPubkey` | JDC → Mint  | Bind miner's `hpub` to a downstream channel                   |
| 0x03 | `ChainTipUpdate`        | JDC → Mint  | New chain tip notification (solo only)                        |
| 0x04 | `MintConnectionSetup`   | Mint → JDC  | Coinbase `scriptPubKey` for solo block templates              |

Miners identify themselves via their **`hpub`** — a bech32m‑encoded 33‑byte secp256k1 public key with the HRP `hpub`. They send it in the Stratum V1 username field, optionally with a worker suffix:

```text
hpub1qy79be66...                # just the pubkey
hpub1qy79be66....rig-1          # pubkey with worker suffix after the first dot
```

The translator/JDC parses the `hpub`, and the mint uses it to route ehash tokens to the right wallet.

### Pool mining mode

Default. Your JDC connects to a vanilla upstream pool and acts as a *sub‑pool* for the miners behind it.

```text
[Miners] ── SV1 ──▶ [translator] ── SV2 ──▶ [ehash-jdc] ── SV2 ──▶ [Pool] ──▶ Bitcoin
                                              │
                                              │  ShareReport (Sv2 ext, Noise)
                                              ▼
                                          [ehash-mint]
                                              ▲
                                  LN/on-chain payments
                                  (trigger keyset rotation)
```

- The pool sees a single SV2 client (your JDC) and pays *you* via PPLNS/PPS/etc. — exactly as it would any other downstream.
- The mint never receives `BlockFoundReport` in this mode (the upstream pool gets the coinbase).
- Payouts are funded by **Lightning liquidity arriving at the mint** (BOLT12 inbound) or by manually funding the mint's on‑chain wallet.

### Solo mining mode

Automatic fallback. If the configured upstreams are unreachable, the JDC connects directly to a Stratum V2 Template Provider and assembles its own block templates.

```text
[Miners] ── SV1 ──▶ [translator] ── SV2 ──▶ [ehash-jdc] ── SV2 ──▶ [Template Provider] ──▶ Bitcoin
                                              │
                                              │  ShareReport + BlockFoundReport
                                              │  + ChainTipUpdate
                                              ▼
                                          [ehash-mint]
                                              ▲
                                       coinbase rewards (after 100 blocks)
```

In solo mode:

- On every Noise handshake the **mint sends `MintConnectionSetup`** with the `scriptPubKey` of an LDK on‑chain address. The JDC uses that as the coinbase output of every template it builds. The static `coinbase_reward_script` field in the JDC config is *ignored* when `[ehash_mint]` is enabled — the mint is the sole authority for the coinbase address.
- The JDC sends `BlockFoundReport` when a share meets network difficulty, and `ChainTipUpdate` on every `SetNewPrevHash` from the TP. The mint counts confirmations and triggers payout after 100 blocks. `ChainTipUpdate` also carries the tip's `n_bits`, which the mint uses to rotate keysets at a difficulty retarget so pre- and post-retarget shares never share a payout pool.
- See [Keyset Lifecycle Specification](https://github.com/PioneerHash/e-sharp/blob/master/specs/keyset-lifecycle.md) for the full state machine, including orphan bucketing.

The JDC switches modes automatically on connection loss/recovery; the mint detects the mode from the message stream it sees.

### How shares become tokens

1. **`ShareReport`.** JDC sends `(pubkey, share_hash, difficulty_ratio)`. `difficulty_ratio` is pre‑computed by the JDC as `share_difficulty / network_difficulty` (an `f64`).
2. **Quote creation.** The mint computes:
   ```text
   amount = max(1, difficulty_ratio * base_reward * multiplier)
   ```
   where `multiplier = block_bonus_multiplier` for `BlockFoundReport`, otherwise `1`. With the defaults (`base_reward = 1_000_000`, `block_bonus_multiplier = 100`), a share at 0.1% of network difficulty is worth `1_000` ehash; a block‑finding share is worth at least `100_000_000`. The amount becomes a Cashu **NUT‑04** mint quote, marked PAID, with the miner's `hpub` as the redeemer.
3. **Token issuance.** The miner discovers the quote (NUT‑28: lookup by pubkey), signs the mint request, and receives blinded Cashu proofs.
4. **Keyset lifecycle.** Every quote is stamped with the currently `ACTIVE` keyset. A keyset moves through states:
   - **`ACTIVE`** — only one keyset is active; new tokens are issued against it.
   - **`CALCULATING`** — payout has been triggered; the mint is waiting for confirmations (block path) or has the funds in hand (LN path) and is computing the ehash:sat ratio.
   - **`ORPHANED`** — the triggering block was reorged out; the keyset is bucketed with the next confirmed block.
   - **`MELTING`** — `ehash_to_sat_ratio` is fixed; miners can redeem until the window closes (default: 2 weeks).
   - **`EXPIRED`** — window closed. Unredeemed ehash is forfeited.

   Full state machine, orphan bucketing rules, and the BOLT12 trigger logic: [`specs/keyset-lifecycle.md`](https://github.com/PioneerHash/e-sharp/blob/master/specs/keyset-lifecycle.md).

---

## Prerequisites

### Hardware

- **CPU**: 4+ cores. The JDC and mint are CPU‑light; Bitcoin IBD and LDK are the bottlenecks.
- **RAM**: 8 GB+. Bitcoin IBD spikes to 6–8 GB.
- **Disk**: 50 GB+ for a pruned Bitcoin Core node. ~700 GB if you keep the full chain.

### Software

- **Rust 1.85+** for building from source. The Nix flake at the repo root pins the exact toolchain — recommended.
- **Bitcoin Core 30+** with multiprocess (IPC) support. The dev environment uses `bitcoin-node` and the embedded Sv2 Template Provider. The pool and JDC `[template_provider_type.BitcoinCoreIpc]` `version` must match the node's major version: Bitcoin Core 31 no longer serves the version 30 mining interface ("Old mining interface (@2) no longer supported"). The Nix flake and `just install-deps` ship 31.0, and `ehash-dev` writes `version = 31`; to run it against a Bitcoin Core 30 `bitcoin-node`, set `ipc_version = 30` under `[bitcoind]` in the `ehash-dev` config.
- **Optional Lightning channel partner.** The mint runs LDK internally, but for testing melt flows you'll want at least one peer (`lnd` 0.20+ or Core Lightning 25.12+).
- **A miner.** Anything that speaks SV1 or SV2 works. The dev environment uses [mujina](https://github.com/PioneerHash/mujina) as a simulated miner.

### Network ports

#### ehash stack ports (network-independent)

| Port  | Service                     | Exposure         | Config key                         |
| ----- | --------------------------- | ---------------- | ---------------------------------- |
| 3333  | Translator SV1 downstream   | Inbound (miners) | `downstream_port` in translator TOML |
| 34265 | JDC SV2 downstream          | localhost or LAN | `listening_address` in JDC TOML    |
| 34266 | `ehash-mint` Sv2 listener   | Inbound from JDC | `[sv2].listen_port`               |
| 8092  | `ehash-mint` HTTP API       | localhost        | `[mint].listen_port`              |
| 9735  | LDK Lightning P2P           | Inbound          | `[ldk].listen_port`              |
| 8093  | LDK web UI *(opt.)*         | localhost        | `[ldk].web_port`                 |
| 9091  | JDC monitoring HTTP         | localhost        | `monitoring_address` in JDC TOML  |
| 9092  | Translator monitoring HTTP  | localhost        | `monitoring_address` in translator TOML |

Port 3333 is the industry-standard stratum port. Miners configure `stratum+tcp://<translator-host>:3333` in their pool settings.

#### Bitcoin network ports (vary by network)

| Service                 | mainnet | testnet4 | signet | regtest |
| ----------------------- | ------- | -------- | ------ | ------- |
| Bitcoin P2P             | 8333    | 18333    | 38333  | 18444   |
| Bitcoin RPC             | 8332    | 18332    | 38332  | 18443   |
| Pool SV2 listen         | 3333    | 43333    | 33333  | 34255*  |
| Pool JDS listen         | 3334    | 43334    | 33334  | 34254   |
| Sv2 Template Provider   | 8442    | 48442    | 38442  | 8442    |

*In the dev environment the local pool uses port 34255 to avoid collision with the translator's downstream port (3333).

#### Connection flow

```
Miner (SV1)           Translator             JDC                 Pool
:3333  <────────────  :3333 downstream       :34265 listen       :3333 (mainnet)
                      upstream ─────────────> connects to JDC
                                             upstream ──────────> pool_port
                                             ──────────────────> ehash-mint :34266
```

In production keep RPC/HTTP on `127.0.0.1` and put a reverse proxy (nginx, Caddy, traefik) in front of the Cashu HTTP API for TLS. Sv2 and Lightning need to be reachable from the JDC and channel peers respectively.

The LDK node is managed through the cdk-ldk-node web UI (dashboard and JSON `/api/*`), which `ehash-mint` binds to `127.0.0.1:[ldk].web_port` only. It can send on-chain funds and open or close channels, so never put it behind the reverse proxy. From another machine, use an SSH tunnel: `ssh -N -L 18093:127.0.0.1:8093 mint-host`, then open `http://127.0.0.1:18093/`. The hashboard GUI opens this tunnel itself for a remote mint. The web server rejects requests whose `Host` is not `localhost` or a loopback IP (DNS rebinding), whose `Origin` is another site, and mutating `/api/*` requests that are not `application/json`. The mint HTTP port has no LDK management routes.

Iroh pair tokens (which admit a client to every Iroh RPC and to share submission over Iroh) are issued by `POST /v1/iroh/pair-token` only to callers that send `Authorization: Bearer <secret>` with `[iroh] pair_token_secret` (or `pair_token_secret_file`, at least 32 characters). Without a secret configured the route is not served. See the operators manual, "Iroh pairing".

---

## Quick start (dev environment)

The fastest way to see ehash end‑to‑end is the bundled regtest dev environment. It launches `bitcoin-node`, `pool_sv2`, `jd_server`, `ehash-jdc`, `ehash-translator`, `mujina-minerd`, `ehash-mint`, `lnd`, and `cln` and wires them together with auto‑generated configs and Noise keys.

### 1. Build the binaries

```bash
# Recommended: enter the pinned Nix shell (Rust toolchain + bitcoind + lnd + cln + protoc)
nix develop

# Or with direnv:
direnv allow

# Build everything (workspace + ehash-jdc + ehash-translator from forks/sv2-apps)
just build-all
```

### 2. Start the dev environment

```bash
just dev          # mprocs TUI — recommended for first run
# or
just dev-up       # background, logs to .ehash-dev/logs/*.log
```

Useful sub‑commands:

```bash
just dev-status           # check what's running
just dev-fund 10          # generate 10 regtest blocks
just dev-logs ehash-mint  # tail a specific service log
just dev-down             # graceful shutdown
just dev-nuke             # SIGKILL + wipe .ehash-dev/
```

### 3. Verify it's working

In the `ehash-dev` pane (or `.ehash-dev/logs/ehash-mint.log`) you should see:

- `ehash-mint` accepting Sv2 connections from the JDC
- `MintConnectionSetup` exchanged on each handshake
- The JDC reaching `JOB_DECLARATION` state and `mujina-minerd` submitting shares

### 4. Use the wallet CLI

In the `user` pane, `EHASH_WALLET_PATH` and `EHASH_MINT_URL` are pre‑set:

```bash
ehash wallet show         # display your hpub (paste into miner's user_identity to mine to it)
ehash quotes list         # list quotes the mint has minted for your pubkey
ehash mint --all          # convert all PAID quotes into Cashu proofs
ehash balance             # local balance
```

---

## Production configuration

For a real deployment you'll write your own `ehash-mint.toml`. The annotated reference is at [`crates/ehash-mint/example.config.toml`](https://github.com/PioneerHash/e-sharp/blob/master/crates/ehash-mint/example.config.toml).

### Generating Noise keys

The mint authenticates JDC connections with a Noise NX handshake. The JDC needs to know the mint's *public* key out‑of‑band; the mint keeps the *secret* key.

```bash
# Two independent 32-byte hex secrets:
openssl rand -hex 32   # → authority_secret_key
openssl rand -hex 32   # → authority_public_key (placeholder — see note)
```

> **Note.** `authority_public_key` and `authority_secret_key` in the mint config must be a real keypair, not two independent random values. The simplest way to generate one today is to start the mint once with placeholder values and let it log the derived public key, or use the `key_utils` helpers from the stratum fork (`Secp256k1SecretKey::new()` → `to_public_key()`). A dedicated `ehash-mint keygen` subcommand is on the roadmap.

The CDK signing seed for issuing Cashu tokens is *separate* from this Noise key. By default it is derived from `authority_secret_key` via SHA‑256 domain separation (`"ehash-mint-cdk-seed" || authority_secret_key`). You can pin a fixed seed instead by setting `mint.mint_seed` to a 32‑byte hex string — useful if you want to rotate the Noise key without invalidating already‑issued tokens.

### `ehash-mint.toml`

Below is a production‑oriented configuration. All keys match the Rust structs in [`crates/ehash-mint/src/config.rs`](https://github.com/PioneerHash/e-sharp/blob/master/crates/ehash-mint/src/config.rs); environment overrides use the `EHASH_MINT__SECTION__KEY` pattern (double underscore as the separator).

```toml
# === Sv2 listener (JDC → mint) ==============================================
[sv2]
listen_host         = "0.0.0.0"
listen_port         = 34266
authority_public_key = "YOUR_NOISE_PUBKEY_HEX"   # 32 bytes
authority_secret_key = "YOUR_NOISE_SECKEY_HEX"   # 32 bytes — keep secret

# === Cashu HTTP API ==========================================================
[mint]
listen_host  = "127.0.0.1"   # put a TLS reverse proxy in front
listen_port  = 8092
name         = "My ehash Mint"
description  = "Self-hosted mining rewards"

# Reward formula: amount = difficulty_ratio * base_reward * multiplier
# multiplier is block_bonus_multiplier for BlockFoundReport, otherwise 1.
base_reward            = 1_000_000   # ehash per share at network difficulty
block_bonus_multiplier = 100         # 100× bonus for finding a block
quote_expiry_secs      = 86_400      # 24h to mint a PAID quote into proofs

# Optional: pin the CDK signing seed independently of authority_secret_key.
# mint_seed = "YOUR_32_BYTE_HEX_SEED"

# === Database ================================================================
[database]
type = "sqlite"
path = "/var/lib/ehash-mint/ehash-mint.db"

# === Bitcoin RPC =============================================================
# Required for solo mining (orphan detection, confirmation counting, coinbase
# value queries). Optional but recommended in pool mode for sanity checks.
[bitcoin_rpc]
host     = "127.0.0.1"
port     = 8332               # 18443 regtest, 18332 testnet, 38332 signet
user     = "bitcoin"
password = "your-rpc-password"

# === Embedded LDK Lightning node =============================================
# Powers melt payouts and BOLT12-triggered keyset rotation.
# Requires [bitcoin_rpc] above to also be configured.
[ldk]
enabled      = true
storage_dir  = "/var/lib/ehash-mint/ldk-data"
listen_host  = "0.0.0.0"
listen_port  = 9735
network      = "bitcoin"      # "bitcoin" | "testnet" | "signet" | "regtest"
fee_percent  = 0.01           # decimal — 0.01 = 1% fee reserve on outbound
min_fee      = 10             # absolute minimum fee in sats
# web_port   = 8093           # LDK web UI + /api/* on 127.0.0.1 only (see below)

# === Keyset lifecycle ========================================================
[keyset]
coinbase_maturity_blocks    = 100        # Bitcoin consensus
melting_duration_secs       = 1_209_600  # 2 weeks
ln_liquidity_threshold_sats = 1_000_000  # min BOLT12 inbound to rotate (1M sats)
mint_fee_percent            = 2.0        # % skimmed before computing ratio
default_min_melt_sats       = 1_000      # minimum melt size
state_check_interval_secs   = 60         # how often to drive state transitions
retarget_detection_enabled  = true       # rotate keysets at a difficulty retarget
retarget_require_epoch_boundary = true   # only retarget at height % 2016 == 0
retarget_poll_interval_secs = 600        # chain-tip poll for retarget detection

# === Logging =================================================================
[logging]
level  = "info"     # trace | debug | info | warn | error
format = "json"     # "json" for aggregation, "text" for humans
```

### Starting the mint

```bash
ehash-mint --config /etc/ehash/ehash-mint.toml
```

Override any field at the command line via env vars — handy for keeping secrets out of the config:

```bash
EHASH_MINT__SV2__AUTHORITY_SECRET_KEY=$(cat /run/secrets/noise.sec) \
EHASH_MINT__BITCOIN_RPC__PASSWORD=$(cat /run/secrets/btcrpc.pw) \
ehash-mint --config /etc/ehash/ehash-mint.toml
```

A minimal systemd unit:

```ini
[Unit]
Description=ehash mint
After=bitcoind.service
Wants=bitcoind.service

[Service]
ExecStart=/usr/local/bin/ehash-mint --config /etc/ehash/ehash-mint.toml
User=ehash
Restart=on-failure
RestartSec=5
LimitNOFILE=65536
EnvironmentFile=-/etc/ehash/ehash-mint.env

[Install]
WantedBy=multi-user.target
```

### JDC configuration

The JDC is configured **via TOML, not command‑line flags.** The full set of upstream / Template Provider options lives in [`forks/sv2-apps/miner-apps/jd-client/config-examples`](https://github.com/PioneerHash/sv2-apps/tree/main/miner-apps/jd-client/config-examples). The piece that ties it to your mint is the `[ehash_mint]` table:

```toml
[ehash_mint]
enabled         = true
address         = "127.0.0.1"          # or the mint's hostname
port            = 34266                # must match [sv2].listen_port in ehash-mint.toml
authority_pubkey = "YOUR_NOISE_PUBKEY"  # mint's authority_public_key, in stratum's
                                       #   compressed-base58 Secp256k1PublicKey form
# pubkey_timeout_secs = 5              # disconnect downstream if RegisterChannelPubkey
                                       #   doesn't arrive within this many seconds
# fallback_log_path = "/var/log/ehash/reports-fallback.log"
```

When `[ehash_mint].enabled = true`, the JDC's static `coinbase_reward_script` is replaced at runtime by whatever the mint sends in `MintConnectionSetup`. **Do not set both;** the mint is authoritative.

---

## The `ehash` CLI wallet

The `ehash` CLI is the reference wallet for end users (including operators testing a deployment).

### Setup

```bash
# Where the wallet keeps its secret key + Cashu proofs
export EHASH_WALLET_PATH=$HOME/.ehash/wallet.json

# Mint URL resolution order (highest to lowest priority):
#   1. --mint flag
#   2. EHASH_MINT_URL env var
#   3. Auto-detected from .ehash-dev/config/ehash-mint.toml (dev env only)
#   4. ~/.ehash/config.toml  (`ehash config set mint_url ...`)
#   5. http://127.0.0.1:3338  (built-in default)
export EHASH_MINT_URL=http://127.0.0.1:8092
```

> The CLI's built‑in default (`3338`) follows Cashu convention; the mint's example config and dev environment use `8092`. Pick one and be consistent — `EHASH_MINT_URL` overrides everything except an explicit `--mint` flag.

### Commands

```bash
# --- wallet management ---------------------------------------------------
ehash wallet init            # create a fresh keypair
ehash wallet init --force    # overwrite an existing wallet
ehash wallet show            # display hpub + hex pubkey
ehash wallet import <hex>    # import a 32-byte hex secret

# --- defaults ------------------------------------------------------------
ehash config show
ehash config set mint_url https://mint.example.com

# --- earning -------------------------------------------------------------
ehash quotes list                   # all quotes for your pubkey
ehash quotes list --state paid      # filter
ehash quotes list --unit ehash      # filter by unit
ehash quotes show <quote_id>
ehash mint <quote_id>               # mint one paid quote into proofs
ehash mint --all                    # mint everything that's paid
ehash balance                       # local proof balance

# --- transferring --------------------------------------------------------
ehash send 1000                     # produce a Cashu token string
ehash send 1000 -n "rig-1 payout"   # with memo
ehash receive cashuB...             # claim a token sent to you

# --- redeeming -----------------------------------------------------------
ehash melt list                     # keysets in MELTING state with their ratios
ehash melt preview 1000             # how many sats would 1000 ehash get me?
ehash melt preview 1000 --keyset <id>
ehash melt pay lnbc1...             # spend ehash to settle a BOLT11 invoice
```

Mining‑to‑a‑specific‑hpub is wired through the SV1 username field. To direct a miner's shares to your wallet, configure it with:

```text
hpub1qy79be66...rig-name
```

…where the prefix is the output of `ehash wallet show` and `rig-name` is any worker label.

---

## Operating your mint

### Health checks

```bash
# CDK info endpoint (this is what integration_mint_api.rs hits)
curl http://127.0.0.1:8092/v1/info

# Live keyset lifecycle states
curl http://127.0.0.1:8092/v1/keysets/lifecycle

# BOLT12 offer for inbound liquidity (triggers keyset rotation when paid)
curl http://127.0.0.1:8092/v1/info/bolt12-offer

# Sv2 listener reachable
nc -zv 127.0.0.1 34266
```

### Triggering a payout

In **pool mode**, you fund the mint with a Lightning payment to its BOLT12 offer:

```bash
OFFER=$(curl -s http://127.0.0.1:8092/v1/info/bolt12-offer | jq -r .offer)
# pay $OFFER from any BOLT12-capable wallet for at least
# keyset.ln_liquidity_threshold_sats (default 1_000_000)
```

The mint receives the payment, freezes the active keyset, computes the ratio, and rotates to a new keyset — all miners with proofs from the closing keyset can now `ehash melt pay <bolt11>` for the duration of `melting_duration_secs`.

In **solo mode**, payouts are triggered automatically when a block found by your miners reaches 100 confirmations. Orphan handling is built in (see [`specs/keyset-lifecycle.md`](https://github.com/PioneerHash/e-sharp/blob/master/specs/keyset-lifecycle.md)).

### Backups

Critical state — losing any of these can lose funds or break redemption:

| What                         | Where (with the example config)              | Risk if lost                                     |
| ---------------------------- | --------------------------------------------- | ------------------------------------------------ |
| Mint Noise authority secret  | `ehash-mint.toml` → `[sv2].authority_secret_key` | JDC can no longer authenticate (recoverable: rotate). |
| CDK signing seed             | derived, or `[mint].mint_seed`                | All issued tokens become un‑mintable. **Catastrophic.** |
| SQLite DB                    | `[database].path`                             | Quotes, keyset state, chain tip history lost.    |
| LDK channel state            | `[ldk].storage_dir`                           | Lightning funds at risk; force‑close with on‑chain recovery only. |
| Bitcoin Core wallet          | bitcoin datadir                               | On‑chain funds lost.                             |

LDK's channel state cannot be backed up by simple file copy while the node is running — use a snapshotting filesystem, stop the mint to copy, or wait for proper SCB tooling.

### Updating

```bash
git pull
git submodule update --init --recursive
just build-all

systemctl restart ehash-mint   # or: pkill -SIGTERM ehash-mint && ...
```

ehash is alpha; review the changelog before upgrading. Database migrations are not yet versioned — back up `ehash-mint.db` first.

---

## Troubleshooting

### "Connection refused" on the Sv2 port

- `systemctl status ehash-mint` / `ps aux | grep ehash-mint`
- `[sv2].listen_port` matches the JDC's `[ehash_mint].port`
- Firewall (`iptables -L`, cloud security groups) — Sv2 must be reachable from the JDC
- If the JDC logs `MintConnectionSetup timeout`, the TCP connection succeeded but the Noise handshake or the post‑handshake message failed — check that `authority_pubkey` on the JDC matches `authority_public_key` on the mint.

### "Quote expired" errors

- `quote_expiry_secs` (default 24h) elapsed before the miner ran `ehash mint`. Bump it for slower miners or run `ehash mint --all` more frequently.
- Clock skew between mint and miner — fix NTP.

### Melt failures

- LDK has no outbound capacity to the destination. Open more channels or run a rebalancing tool.
- The keyset is no longer in `MELTING` (`curl /v1/keysets/lifecycle`) — its window expired.
- The invoice is malformed BOLT11 (`lightning-decodeinvoice` to verify).

### Tokens not issuing

- `MintConnectionSetup` not exchanged → JDC ↔ mint Noise handshake is failing. Mismatched authority key is the usual cause.
- JDC reports `RegisterChannelPubkey timeout` → translator is not parsing `hpub` from the SV1 `mining.authorize` username. Check the miner's username actually starts with `hpub1...`.
- Mint logs no `ShareReport` → translator/JDC isn't getting valid SV2 shares; check downstream chain.

### Mujina warns about non‑integer difficulty

Cosmetic, see [`docs/known-issues.md`](https://github.com/PioneerHash/e-sharp/blob/master/docs/known-issues.md). Mining still works.

### Getting help

1. **Logs first.** `.ehash-dev/logs/` in dev, `journalctl -u ehash-mint` in prod.
2. **Specs.** [`specs/`](https://github.com/PioneerHash/e-sharp/tree/master/specs) for protocol‑level questions.
3. **Issues.** [github.com/PioneerHash/e-sharp/issues](https://github.com/PioneerHash/e-sharp/issues).
4. **Roadmap.** [PioneerHash project board](https://github.com/orgs/PioneerHash/projects/2).

---

## Going further

### Deep dives

- [Architecture](https://github.com/PioneerHash/e-sharp/blob/master/docs/architecture.md) — crate map, fork dependencies, Pool vs. Solo data flow.
- [Sv2 messages](https://github.com/PioneerHash/e-sharp/blob/master/specs/sv2-messages.md) — wire formats, design rationale.
- [Keyset lifecycle](https://github.com/PioneerHash/e-sharp/blob/master/specs/keyset-lifecycle.md) — state machine, payout calculation, orphan bucketing.
- [JDC state machine](https://github.com/PioneerHash/e-sharp/blob/master/docs/jdc-state-machine-plan.md) — pool/solo fallback internals.
- [Test coverage](https://github.com/PioneerHash/e-sharp/blob/master/docs/test-coverage.md) — what the E2E suite exercises today, what's still missing.

### Production hardening

- TLS terminate the Cashu HTTP API (port 8092) with nginx/Caddy/traefik; never expose it directly.
- Never proxy or port-forward the LDK web UI (`[ldk].web_port`); reach it over an SSH tunnel.
- Keep `[iroh] pair_token_secret` in a secret file or env var, not in a config file under version control or the Nix store; leave it unset if you do not pair clients through the mint.
- Strict firewall rules: 34266 only from your JDC's IP, 9735 only to known channel peers.
- Run `ehash-mint` as an unprivileged user with `ProtectSystem=strict` in systemd.
- Aggregate JSON logs (`logging.format = "json"`) into Loki/ELK and alert on `ERROR` lines.
- Consider an HSM or `systemd-creds`/sops for the Noise authority secret.
- Run a redundant Lightning node (LND/CLN as channel partner) so a single LDK failure doesn't strand outbound capacity.

### Contributing

ehash is open source and small. Bug reports, RFCs, and PRs are all welcome at [github.com/PioneerHash/e-sharp](https://github.com/PioneerHash/e-sharp).

---

## Summary

You now have a running ehash mint. Miners point their SV1 client at your translator with their `hpub` in the username field; their shares become Cashu quotes; their proofs become melt receipts when payouts unlock. You're the mint — you set the rules, you hold the keys, you absorb the risk.

Your miners will use `ehash-forge` (desktop GUI) or the mobile companion app to manage their wallets and redeem tokens — see the [User Guide](user-guide.md) for what to share with them.

Welcome to the future of mining payouts.
