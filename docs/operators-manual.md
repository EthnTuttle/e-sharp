> Last updated: 2026-06-23 | ehash v0.1.x

# ehash Operators Manual

## Table of Contents

1. [Overview](#1-overview)
2. [Prerequisites](#2-prerequisites)
3. [Installation](#3-installation)
4. [Configuration](#4-configuration)
5. [Secrets & Key Management](#5-secrets--key-management)
6. [Service Management](#6-service-management)
7. [Network & Firewall](#7-network--firewall)
8. [Backups & Disaster Recovery](#8-backups--disaster-recovery)
9. [Monitoring & Logging](#9-monitoring--logging)
10. [Tranche Configuration](#10-tranche-configuration)
11. [Keyset Lifecycle Operations](#11-keyset-lifecycle-operations)
12. [Upgrades](#12-upgrades)
13. [Machine Migration](#13-machine-migration)
14. [Troubleshooting](#14-troubleshooting)

---

## 1. Overview

ehash-mint is the core daemon of the ehash protocol. It issues Cashu ecash tokens as bearer representations of Bitcoin mining shares submitted via Stratum V2.

The mint manages a multi-service stack:

- **Sv2 Noise listener** (:34266) — accepts encrypted share reports from JDC
- **Cashu HTTP API** (:8092) — serves NUT-compliant token operations (mint, melt, swap)
- **CDK mint engine** — blind-signs ecash tokens proportional to proof-of-work
- **Keyset lifecycle manager** — state machine tracking payout events (blocks found, LN payments)
- **LDK Lightning node** (:9735) — processes melt payouts (ehash tokens to sats)
- **SQLite database** — stores keyset state, token accounting, chain tips
- **Iroh P2P endpoint** — NAT-traversing connectivity for GUI/mobile wallets

The system is custodial: the mint holds mining revenue and honors token redemptions. It is account-free: miners are identified by disposable secp256k1 keypairs (bech32m "hpub" addresses). Privacy comes from Cashu blind signatures — the mint cannot link token issuance to redemption.

```
┌─────────┐   SV1    ┌────────────┐  SV2   ┌─────────┐  SV2   ┌──────┐
│  Miner  │ ──────── │ Translator │ ────── │   JDC   │ ────── │ Pool │
│ (ASIC)  │          │ (SV1→SV2)  │        │         │        │      │
└─────────┘          └────────────┘        └────┬────┘        └──────┘
                                                │
                                      Sv2 Noise │ ext 0x0100
                                                │
                                                ▼
                                        ┌───────────────┐
                                        │  ehash-mint   │
                                        │               │
                                        │ ┌───────────┐ │     ┌──────────┐
                                        │ │Sv2Listener│ │     │ehash-cli │
                                        │ └─────┬─────┘ │     └────┬─────┘
                                        │       ▼       │          │
                                        │ ┌───────────┐ │          │ HTTP
                                        │ │  CDK Mint │ │◀─────────┘
                                        │ └─────┬─────┘ │
                                        │       ▼       │     ┌──────────┐
                                        │ ┌───────────┐ │     │  Forge   │
                                        │ │ LDK Node  │ │◀────│  (GUI)   │
                                        │ └───────────┘ │Iroh └──────────┘
                                        └───────────────┘
```

**Operational modes:**

| Mode | Pool Connection | Payout Trigger |
|------|----------------|----------------|
| Pool mining | Connected to upstream SV2 pool | Inbound LN payment >= threshold |
| Solo mining | Direct to template provider | Block found (100-block maturity) |
| Fallback | Auto-switch on pool disconnect | Solo triggers while disconnected |

---

## 2. Prerequisites

**Hardware:**
- x86_64 Linux machine (dedicated or VPS)
- 4+ GB RAM (8 GB recommended with LDK)
- 50+ GB disk for Bitcoin Core chainstate (pruned) or 700+ GB (full)
- SSD required for LDK and SQLite performance

**Software:**
- Linux (NixOS recommended; Debian/Ubuntu supported)
- Nix package manager (flakes enabled)
- Bitcoin Core synced to chain tip (regtest for testing, mainnet for production)
- Network connectivity for Lightning peers and miner connections

**Knowledge assumed:**
- systemd service management
- Basic Bitcoin/Lightning operations
- Nix flake builds (or willingness to learn the 3-command workflow)

---

## 3. Installation

### NixOS (recommended)

The ehash flake exposes a NixOS module and binary packages:

```bash
# Build the mint binary
nix build .#ehash-mint

# Build all binaries (mint, jdc, translator)
nix build .#ehash-stack

# Add to your NixOS configuration flake inputs
inputs.ehash.url = "github:PioneerHash/e-sharp";
```

In your NixOS configuration:

```nix
{ inputs, ... }:
{
  imports = [ inputs.ehash.nixosModules.ehash-mint ];

  services.ehash-mint = {
    enable = true;
    configFile = "/etc/ehash/config.toml";
    stateDirectory = "ehash-mint";
  };
}
```

### Non-NixOS (manual)

```bash
# Build from source
nix build .#ehash-mint
cp result/bin/ehash-mint /usr/local/bin/

# Or copy the Nix closure to a remote host
nix copy --to ssh://your-server .#ehash-mint
```

### Binary placement

| Binary | Purpose |
|--------|---------|
| `ehash-mint` | Main daemon |
| `ehash-jdc` | Job Declarator Client (connects miners to pool + mint) |
| `ehash-translator` | SV1-to-SV2 protocol translator for older ASICs |

---

## 4. Configuration

The canonical configuration reference is `crates/ehash-mint/example.config.toml` in the repository. This section explains the rationale behind each section — what to set and why.

### Quick-reference table

| Parameter | Default | What it controls |
|-----------|---------|------------------|
| `sv2.listen_port` | 34266 | Noise listener for JDC connections |
| `sv2.authority_secret_key` | — | Noise authentication (KEEP SECRET) |
| `sv2.authority_public_key` | — | Shared with JDC config |
| `mint.listen_port` | 8092 | Cashu HTTP API |
| `mint.base_reward` | 1,000,000 | Ehash tokens per share at network difficulty |
| `mint.block_bonus_multiplier` | 100 | Extra reward for block-finding shares |
| `mint.quote_expiry_secs` | 86,400 | Time miners have to redeem quotes (24h) |
| `database.path` | `./ehash-mint.db` | SQLite keyset lifecycle storage |
| `keyset.melting_expiry_blocks` | 2,016 | Melt window duration (~2 weeks) |
| `keyset.ln_liquidity_threshold_sats` | 1,000,000 | LN payment amount that triggers rotation |
| `keyset.mint_fee_percent` | 2.0 | Operator fee on payouts |
| `keyset.default_min_melt_sats` | 1,000 | Minimum melt amount |
| `ldk.listen_port` | 9735 | Lightning P2P port |
| `ldk.web_port` | unset | LDK web UI and `/api/*` on 127.0.0.1 (the GUI sets mint port + 2) |
| `iroh.pair_token_secret` / `iroh.pair_token_secret_file` | unset | Operator secret for `POST /v1/iroh/pair-token`; route not served when unset |
| `logging.format` | `"text"` | `"json"` for production (journald) |
| `rate_limit.global_rpm` | 120 | HTTP requests per minute per IP |

### Section walkthrough

**`[sv2]`** — The Noise-encrypted listener that receives share reports from JDC. The authority keypair authenticates the connection; JDC must have the matching public key. Bind to `0.0.0.0` only if JDC runs on a different machine; prefer `127.0.0.1` for co-located deployments.

**`[mint]`** — Controls the HTTP API and token economics. `base_reward` and `block_bonus_multiplier` determine how many ehash tokens a share earns. Higher `base_reward` means more tokens per share (larger supply, smaller per-token sat value at melt). `quote_expiry_secs` sets how long miners have to claim tokens after shares are reported.

**`[database]`** — SQLite is the default. CDK recommends postgres for production at scale (better online backup tooling, concurrent readers). The database holds keyset lifecycle state — losing it means tokens become unredeemable.

**`[bitcoin_rpc]`** — Required for solo mining mode (orphan detection, coinbase value queries, confirmation counting). Not needed in pure pool mode. Use the cookie file for auth when co-located; otherwise use rpcauth with a strong password.

**`[ldk]`** — Enables Lightning melt payouts. Without LDK, the mint can issue tokens but cannot settle them to sats. `fee_percent` is the LN routing fee budget. `storage_dir` is the highest-risk data directory (see Backups). `web_port` enables the node management web UI on `127.0.0.1` (see [LDK node management](#ldk-node-management)).

**`[keyset]`** — State machine parameters. `melting_expiry_blocks` (2016 = ~2 weeks) controls how long miners have to redeem. `coinbase_maturity_blocks` (100) is Bitcoin consensus. `state_check_interval_secs` controls how frequently the mint checks for state transitions. `retarget_detection_enabled` (default true) rotates keysets forward at each difficulty retarget so pre- and post-retarget shares never share a payout pool; leave `retarget_require_epoch_boundary = true` on mainnet, and `retarget_poll_interval_secs` (600) is how often the mint polls `[bitcoin_rpc]` for the tip as a backstop when no JDC is connected.

**`[iroh]`** — The operator secret for issuing Iroh pair tokens (see [Iroh pairing](#iroh-pairing)). Leave it unset unless you pair new clients through the mint; set `pair_token_secret_file` (or the `EHASH_MINT__IROH__PAIR_TOKEN_SECRET` env var) rather than putting the value in a config file.

**`[[tranches]]`** — Difficulty bands for share classification. See [Tranche Configuration](#10-tranche-configuration).

**`[logging]`** — Set `format = "json"` for production; journald captures structured JSON for querying with `journalctl`.

### Environment variable overrides

All settings can be overridden via environment variables:

```
EHASH_MINT__<SECTION>__<FIELD>=value
```

Examples:
```bash
EHASH_MINT__SV2__LISTEN_PORT=34267
EHASH_MINT__MINT__BASE_REWARD=2000000
EHASH_MINT__LOGGING__LEVEL=debug
EHASH_MINT__BITCOIN_RPC__HOST=10.0.0.1
```

This is the recommended pattern for injecting secrets (via `EnvironmentFile=` in systemd).

---

## 5. Secrets & Key Management

The mint holds secrets whose disclosure or loss is catastrophic:

| Secret | What it protects | Loss consequence |
|--------|-----------------|------------------|
| `authority_secret_key` | Sv2 Noise authentication | Impersonation; unauthorized share injection |
| `mint_seed` | CDK token signing key derivation | All issued tokens become invalid |
| `bitcoin_rpc.password` | RPC access to Bitcoin Core | Unauthorized node control |
| `iroh.key` | P2P identity (Ed25519) | Loss of client connectivity |
| `iroh.pair_token_secret` | Issuing Iroh pair tokens | Anyone holding it can admit their node to the Iroh allowlist (all RPCs, share submission) |
| LDK seed (in `storage_dir`) | Lightning wallet keys | **Lost channel funds** |

### The threat: world-readable Nix store

On a Nix-based deployment, `/nix/store` is world-readable. Secrets embedded in config files evaluated into the store are exposed to every local user. Never put secret values in a `.nix` file or derivation.

### sops-nix setup (recommended)

sops-nix encrypts secrets at rest (age encryption, SSH host key as identity) and decrypts each to `/run/secrets/<name>` (tmpfs) at system activation:

```nix
sops.secrets."ehash-mint-env" = {
  sopsFile = ./secrets/ehash-mint.env;
  owner = "ehash-mint";
  restartUnits = [ "ehash-mint.service" ];
};
```

The `.sops.yaml` `creation_rules` list recipients (machine SSH keys converted via `ssh-to-age`). Per-secret `owner` ensures only the service user can read.

### Delivering secrets to the daemon

**Option 1: EnvironmentFile (recommended for secrets as env vars)**

```ini
# /run/secrets/ehash-mint-env (decrypted by sops-nix)
EHASH_MINT__SV2__AUTHORITY_SECRET_KEY=1b7e...
EHASH_MINT__MINT__MINT_SEED=your-32-byte-hex
EHASH_MINT__BITCOIN_RPC__PASSWORD=rpc-password
EHASH_MINT__IROH__PAIR_TOKEN_SECRET=output-of-openssl-rand-hex-32
```

```ini
# In the systemd unit
[Service]
EnvironmentFile=/run/secrets/ehash-mint-env
```

**Option 2: LoadCredential (recommended for DynamicUser)**

```ini
[Service]
LoadCredential=authority_key:/run/secrets/ehash-authority-key
```

Credentials are exposed at `/run/credentials/ehash-mint.service/authority_key`.

### Key generation

```bash
# Generate Sv2 authority keypair (32 bytes hex)
openssl rand -hex 32

# Generate mint seed (if you want it independent of authority key)
openssl rand -hex 32
```

If `mint_seed` is not set in config, it is derived from `authority_secret_key` via SHA-256 domain separation. Setting it explicitly decouples transport authentication from token signing.

### Key custody = backup

Losing the `mint_seed` or LDK keys is a fund-loss event, not just a disclosure event. Maintain encrypted offsite backups of all secrets. See [Backups & Disaster Recovery](#8-backups--disaster-recovery).

---

## 6. Service Management

### systemd unit

```ini
[Unit]
Description=ehash-mint daemon
After=bitcoind.service
Requires=bitcoind.service

[Service]
Type=exec
ExecStart=/usr/local/bin/ehash-mint --config /etc/ehash/config.toml
Restart=on-failure
RestartSec=5
StartLimitBurst=3
StartLimitIntervalSec=60

StateDirectory=ehash-mint
EnvironmentFile=/run/secrets/ehash-mint-env
KillSignal=SIGTERM
TimeoutStopSec=30

User=ehash-mint
Group=ehash-mint

[Install]
WantedBy=multi-user.target
```

**Key choices:**
- `Type=exec` — the binary runs in the foreground; no forking dance.
- `Restart=on-failure` + `RestartSec=5` — restarts on crash but not on clean exit. 5-second delay prevents hammering.
- `StartLimitBurst=3` / `StartLimitIntervalSec=60` — 3 crashes in 60 seconds stops the crash-loop.
- `TimeoutStopSec=30` — gives the mint time to flush SQLite and close LDK channels before SIGKILL.
- `After=bitcoind.service` — ensures Bitcoin Core is up before the mint starts.

### Hardening drop-in

Create `/etc/systemd/system/ehash-mint.service.d/security.conf`:

```ini
[Service]
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
SystemCallFilter=@system-service
SystemCallErrorNumber=EPERM
MemoryDenyWriteExecute=yes
ReadWritePaths=/var/lib/ehash-mint
LimitNOFILE=65536
```

`StateDirectory=ehash-mint` ensures `/var/lib/ehash-mint` stays writable even under `ProtectSystem=strict`. This resolves the conflict between sandbox and persistent state.

Measure hardening with:

```bash
systemd-analyze security ehash-mint.service
```

### SIGTERM handling

On `systemctl stop`, the mint receives SIGTERM and must:
1. Stop accepting new Sv2 connections
2. Flush the SQLite WAL to disk
3. Close LDK channels gracefully (persist final state)
4. Exit cleanly

If the daemon is launched through a shell wrapper (common with Nix), ensure the final command uses `exec` so SIGTERM reaches the binary, not the shell.

### DynamicUser alternative

For maximum isolation, use `DynamicUser=yes` — systemd assigns an ephemeral UID. Combined with `StateDirectory=ehash-mint`, persistent data survives across restarts despite the dynamic UID.

---

## 7. Network & Firewall

### Port map

```
┌─────────────────────────────────────────────────────────────────┐
│                        ehash-mint host                           │
│                                                                 │
│  ┌─────────────┐     ┌──────────────┐     ┌──────────────┐    │
│  │ Translator  │     │  ehash-mint  │     │  ehash-mint  │    │
│  │   :3333     │     │  HTTP :8092  │     │  Sv2 :34266  │    │
│  │   (SV1)     │     │  (Cashu API) │     │  (Noise)     │    │
│  └──────┬──────┘     └──────┬───────┘     └──────┬───────┘    │
│         │                   │                    │             │
│    LAN only           localhost only        localhost only      │
│    (miners)           (behind Caddy)        (JDC connects)     │
│                                                                 │
│  ┌─────────────┐     ┌──────────────┐     ┌──────────────┐    │
│  │   Caddy     │     │  LDK P2P     │     │    Iroh      │    │
│  │   :443      │     │   :9735      │     │  (ephemeral) │    │
│  │   (TLS)     │     │  (Lightning) │     │  (QUIC/UDP)  │    │
│  └──────┬──────┘     └──────┬───────┘     └──────┬───────┘    │
│         │                   │                    │             │
│    Public               Public              NAT-traversing     │
│    (wallets)           (LN peers)          (GUI/mobile)        │
└─────────────────────────────────────────────────────────────────┘
```

| Port | Protocol | Service | Exposure | Auth boundary |
|------|----------|---------|----------|---------------|
| 3333 | TCP (SV1 stratum) | Translator | LAN | Username = hpub |
| 8092 | HTTP | Cashu API | localhost (proxy in front) | Rate limiting |
| 34266 | TCP (Sv2 Noise) | Mint Sv2 listener | localhost | Noise authority key |
| 443 | HTTPS | Caddy reverse proxy | Public | TLS + rate limit |
| 9735 | TCP | LDK Lightning P2P | Public | Lightning protocol |
| `ldk.web_port` | HTTP | LDK web UI + `/api/*` | 127.0.0.1 only (SSH tunnel) | Loopback bind + Host/Origin check, no credentials |
| ephemeral | UDP (QUIC) | Iroh endpoint | NAT-traversing | NodeId allowlist; pair tokens need the operator secret |

### Caddy TLS proxy for the HTTP API

The mint binds its HTTP API to `127.0.0.1:8092`. Put Caddy in front for TLS termination:

```
mint.yourdomain.com {
    reverse_proxy localhost:8092
    rate_limit {
        zone mint_api {
            key    {remote_host}
            events 120
            window 60s
        }
    }
}
```

Caddy auto-provisions and renews Let's Encrypt certificates.

### LDK node management

Channels, peers and the on-chain wallet are managed through the cdk-ldk-node web UI: an HTML dashboard plus the JSON `/api/*` routes that the hashboard GUI uses. `ehash-mint` serves it on `127.0.0.1:<ldk.web_port>` and never on a public address. The mint HTTP API (8092) has no LDK management routes, so the Caddy config above exposes none.

The web UI has no login. It can send the on-chain balance anywhere and force-close channels, so:

- Do not reverse-proxy it or forward its port with a firewall rule.
- From another machine, use an SSH tunnel:

  ```
  ssh -N -L 18094:127.0.0.1:8094 operator@mint-host
  # then browse or curl http://127.0.0.1:18094/
  ```

  The hashboard GUI opens the same kind of forward for a remote mint (local port = remote port + 10000).
- The server rejects requests whose `Host` is not `localhost` or a loopback IP, which stops DNS rebinding from a browser on the mint host. It also rejects a request whose `Origin` is not the server itself, and any mutating `/api/*` request that is not `application/json`, so a cross-site page cannot send one without a CORS preflight.
- It does not authenticate local processes: any process on the mint host that can connect to the loopback port can use it. Do not run untrusted users or services on the mint host.

### Iroh pairing

The Iroh endpoint only serves NodeIds on its allowlist (`admission.json` next to the database). A new client joins it by presenting a one-time pair token over Iroh. Being on the allowlist grants every Iroh RPC and SV2-over-Iroh share submission, so tokens are issued only to the operator:

- `POST /v1/iroh/pair-token` requires `Authorization: Bearer <secret>`, where the secret is `[iroh] pair_token_secret` or the contents of `pair_token_secret_file`. It must be at least 32 characters (`openssl rand -hex 32`). A missing or wrong secret gets 401.
- With no secret configured the route is not served (404). An invalid secret config (both sources set, unreadable file, too short) stops the mint at startup.
- A token is single-use and valid for 10 minutes. At most 32 are outstanding; issuing more evicts the oldest.

Issue a token on the mint host, or through the Caddy proxy over TLS:

```bash
curl -s -X POST -H "Authorization: Bearer $(cat /run/secrets/ehash-pair-token-secret)" \
  http://127.0.0.1:8092/v1/iroh/pair-token
# {"pair_token":"<64 hex>","node_id":"<mint NodeId>","pairing_uri":"ehash://connect?ticket=...&pair=..."}
```

Give the `pairing_uri` (or the token) to the client, for example as `pair_token` in the `ehash-lnurl-proxy` config. You can also block the route at the proxy (`respond /v1/iroh/pair-token 404` in Caddy) and only issue tokens from the mint host.

### Sv2 Noise port

The Sv2 listener speaks raw Noise-encrypted TCP — it **cannot** be TLS-terminated by a reverse proxy. Its security boundary is:
- The Noise authority key (cryptographic authentication)
- Firewall rules restricting access to localhost or known JDC hosts

If JDC is co-located: bind to `127.0.0.1`. If remote: restrict via firewall to the JDC's IP.

### Firewall rules (nftables example)

```bash
# Allow miners to reach translator (LAN only)
nft add rule inet filter input iifname "eth0" tcp dport 3333 ip saddr 192.168.0.0/24 accept

# Allow Lightning peers
nft add rule inet filter input tcp dport 9735 accept

# Allow HTTPS (Caddy)
nft add rule inet filter input tcp dport 443 accept

# Block direct access to mint HTTP API and Sv2 port from outside
nft add rule inet filter input tcp dport 8092 drop
nft add rule inet filter input tcp dport 34266 ip saddr != 127.0.0.1 drop
```

### Bitcoin Core RPC

Always bind to localhost (`rpcbind=127.0.0.1`). Use cookie file authentication when co-located.

---

## 8. Backups & Disaster Recovery

The ehash stack has **three loss domains** with fundamentally different backup strategies:

```
┌─────────────────────────────────────────────────────────────────┐
│                    Three Loss Domains                            │
├─────────────────────┬────────────────────┬──────────────────────┤
│   bitcoind state    │  CDK SQLite DB     │   LDK channel state  │
│                     │                    │                      │
│   Rederivable       │  Non-rederivable   │   Non-rederivable    │
│   (resync from      │  (keyset state,    │   (channel funds,    │
│    network)         │   token records)   │    balance data)     │
│                     │                    │                      │
│   Loss = time       │  Loss = broken     │   Loss = LOST FUNDS  │
│                     │  tokens            │                      │
│                     │                    │                      │
│   Strategy:         │  Strategy:         │   Strategy:          │
│   Pruning OK.       │  Backup before     │   CONTINUOUS ATOMIC  │
│   No special        │  upgrades.         │   PERSISTENCE.       │
│   backup needed.    │  sqlite3 .backup   │   Never snapshot     │
│                     │  or VACUUM INTO.   │   a live node.       │
└─────────────────────┴────────────────────┴──────────────────────┘
```

### bitcoind chainstate

Rederivable — losing it costs a resync, not money. Enable pruning unless you need `txindex`. No special backup procedure required.

### CDK SQLite keyset DB

Contains all keyset lifecycle state and is tied to the mint seed. Loss means outstanding tokens become unredeemable.

**Safe backup procedure** (live database with WAL mode):

```bash
# CORRECT: consistent snapshot via sqlite3 built-in backup
sqlite3 /var/lib/ehash-mint/ehash-mint.db ".backup /backup/ehash-mint-$(date +%Y%m%d).db"

# CORRECT: alternative — VACUUM INTO creates a standalone copy
sqlite3 /var/lib/ehash-mint/ehash-mint.db "VACUUM INTO '/backup/ehash-mint-$(date +%Y%m%d).db'"

# WRONG: never cp/rsync a live WAL-mode SQLite file
# cp /var/lib/ehash-mint/ehash-mint.db /backup/  # DO NOT DO THIS
```

Run backups daily and always before upgrades.

### LDK channel state — the sharpest edge

LDK's persistence model is blocking by design: `ChannelMonitor` updates must be written to disk **before the call returns**. This prevents state-ahead-of-storage loss. Consequences:

- **Never snapshot a live LDK node.** A point-in-time copy can capture torn state that is worse than no backup.
- **Restoring a ChannelManager against stale monitors is unrecoverable.** Mismatched state means lost funds.
- **Static Channel Backups (SCBs) do not capture live balance.** They only store channel config; recovery relies on peer honesty.

**Correct strategy:** Redundant, real-time ChannelMonitor persistence (ideally to a separate device or remote). The LDK storage directory should be on reliable storage (SSD, no fragile NFS). Monitor disk health aggressively — if `TimeoutStopSec` kills the daemon before LDK finishes persisting, channels are at risk.

### Key custody

Secrets (`mint_seed`, `authority_secret_key`, LDK keys, `iroh.key`) are themselves a loss domain. Maintain encrypted offsite copies. Test recovery from backup annually.

---

## 9. Monitoring & Logging

### JSON logging

Set `[logging] format = "json"` in config for production. The tracing stack emits structured JSON to stdout, which systemd captures via journald:

```bash
# View recent mint logs
journalctl -u ehash-mint -f

# Filter for share processing
journalctl -u ehash-mint --output=json | jq 'select(.MESSAGE | contains("share"))'

# View errors only
journalctl -u ehash-mint -p err
```

### Key log lines to watch

| Event | Log content | Action if missing/wrong |
|-------|------------|------------------------|
| Share reported | `share_reported pubkey=... tranche=...` | Check JDC connection, Sv2 handshake |
| Quote created | `quote_created amount=... pubkey=...` | Check tranche config |
| Keyset rotation | `keyset_rotating trigger=...` | Verify block confirmation or LN payment |
| Melt executed | `melt_complete sats=... keyset=...` | Check LDK health, channel liquidity |
| LDK persistence | `channel_monitor_persisted` | If slow, check disk I/O |
| Connection drop | `sv2_connection_closed reason=...` | Check network, firewall, key mismatch |

### Prometheus metrics

When metrics are enabled, the following counters/histograms are exposed:

| Metric | Type | Description |
|--------|------|-------------|
| `shares_reported_total` | counter | Total shares processed (by tranche) |
| `quotes_created_total` | counter | Quotes issued |
| `melts_total` | counter | Successful melts |
| `melts_failed_total` | counter | Failed melt attempts |
| `keyset_rotations_total` | counter | State transitions |
| `ldk_payments_total` | counter | LN payments sent |
| `http_request_duration_seconds` | histogram | API latency |
| `sv2_connections_active` | gauge | Current JDC connections |

### Alerting priorities

1. **LDK persistence failures** — immediate page (fund risk)
2. **SQLite write errors** — immediate page (data loss risk)
3. **Crash-loop (>3 restarts/minute)** — high priority
4. **Zero shares for >10 minutes** — investigate (miner disconnect or upstream issue)
5. **Rate limit 429s spike** — informational (possible DoS or misconfigured client)

---

## 10. Tranche Configuration

Tranches classify mining shares into difficulty bands, creating distinct token tiers with different scarcity and redemption value.

### The 5-band system

| Tranche | Hardware Class | Difficulty Ratio | base_reward | weight |
|---------|---------------|-----------------|-------------|--------|
| **Iron** | Bitaxe, Nerdminer (<2 TH/s) | < 1e-10 | 1000 | 1 |
| **Bronze** | S9, S19, S21 singles (2-500 TH/s) | 1e-10 to 4e-9 | 200 | 2 |
| **Silver** | S21 farms (500 TH/s - 16 PH/s) | 4e-9 to 1.3e-7 | 40 | 4 |
| **Gold** | Medium farms (16-500 PH/s) | 1.3e-7 to 4e-6 | 8 | 8 |
| **Firstfruit** | Large operations (500+ PH/s) | 4e-6 to 1.0 | 2 | 16 |

### How it works

Each share's `difficulty_ratio` (share_difficulty / network_difficulty) determines its tranche. The token amount is:

```
delta  = difficulty_ratio - tranche.floor
amount = delta * tranche.base_reward
```

The delta-from-floor formula means shares at a tranche boundary earn zero for that tranche — no discontinuous jumps to game.

### Supply compression + value concentration

- **Lower base_reward at higher tiers** = fewer tokens minted (supply compression)
- **Higher weight at higher tiers** = larger share of sat pool at redemption (value concentration)
- Net effect: Iron tokens are abundant and low-value; Firstfruit tokens are scarce and individually high-value

### Configuration example

```toml
[[tranches]]
floor = 0.0
ceiling = 1e-10
base_reward = 1000
weight = 1

[[tranches]]
floor = 1e-10
ceiling = 4e-9
base_reward = 200
weight = 2

[[tranches]]
floor = 4e-9
ceiling = 1.3e-7
base_reward = 40
weight = 4

[[tranches]]
floor = 1.3e-7
ceiling = 4e-6
base_reward = 8
weight = 8

[[tranches]]
floor = 4e-6
ceiling = 1.0
base_reward = 2
weight = 16
```

### Validation rules

- Bands must be sorted by floor (ascending)
- No overlap: `t[i].ceiling <= t[i+1].floor`
- Each band: `floor < ceiling`
- `base_reward > 0`, `weight > 0`

### Calibration guidance

Share rate per hardware at various difficulties (shares/hour):

| Hardware | Hashrate | Typical Vardiff | Shares/hr | Tranche |
|----------|----------|----------------|-----------|---------|
| Nerdminer | 2 GH/s | 256 | ~26 | Iron |
| Bitaxe BM1366 | 500 GH/s | 1,024 | ~409 | Iron |
| S9 | 14 TH/s | 32,768 | ~358 | Bronze |
| S21 | 200 TH/s | 466,000 | ~360 | Bronze |
| S21 XP Hyd | 473 TH/s | 1,048,576 | ~378 | Silver |
| Small farm (20x S21) | 4 PH/s | 8,388,608 | ~400 | Silver |
| Medium farm | 40 PH/s | 67,108,864 | ~500 | Gold |

Miners are pinned to a tranche by their hardware's natural vardiff assignment. They cannot choose their tranche without changing physical hardware.

> **For miners**: Your hardware determines your tranche automatically. No action needed — see User Guide for what this means for your tokens.

---

## 11. Keyset Lifecycle Operations

Each active tranche has one ACTIVE keyset at a time. When a payout event occurs, all active keysets rotate through a state machine:

### State machine

```
                         [Block Found]
ACTIVE ──────────────────────────────────────────> CALCULATING
   │                                                    │
   │                                                    │ [Orphaned]
   │                                                    ▼
   │                                                ORPHANED ──┐
   │                                                    ^      │
   │                                                    │      │ [re-org]
   │                                                    └──────┘
   │                                                    │
   │ [LN Payment >= threshold]                          │ [100 confirmations]
   │                                                    │
   └────────────> CALCULATING ──────────────────────────┴──> MELTING ──> EXPIRED
                  (instant for LN)                              │
                                                                │ [melting_expiry_blocks]
                                                                ▼
                                                            EXPIRED
```

### State definitions

| State | Duration | What's happening |
|-------|----------|------------------|
| ACTIVE | Until payout trigger | Accepting shares, issuing quotes |
| CALCULATING | Seconds (LN) to hours (block maturity) | Computing payout ratio |
| ORPHANED | Until next block confirms | Tokens bucketed for next payout |
| MELTING | ~2 weeks (2016 blocks) | Miners can redeem tokens for sats |
| EXPIRED | Terminal | Unredeemed tokens forfeited |

### Payout triggers

**BlockFound (solo mode):**
1. JDC sends `BlockFoundReport`
2. Mint asks its Bitcoin node (`getblockheader`) for the block's height and parent, then waits until the node reports 100 blocks on top of it. If the node does not have the block yet or cannot be reached, the height stays unknown and no confirmations are counted until it answers; tips reported by JDC are never used to count confirmations
3. Queries coinbase value via Bitcoin RPC
4. Computes per-tranche ratios: `available_sats = coinbase_sats - fee_sats`
5. Transitions to MELTING

**LnPayment (pool mode):**
1. Inbound BOLT12/LNURL payment >= `ln_liquidity_threshold_sats`
2. Immediate calculation (amount already known)
3. Transitions to MELTING

### Melting window

During MELTING (default 2016 blocks, ~2 weeks), miners burn tokens and receive sats via Lightning. The ratio is fixed for the entire window:

```
payout_sats = floor(ehash_amount * ehash_to_sat_ratio)
```

The window opens and closes on the same clock: the Bitcoin node's block count. Tips reported by JDC (or any other Sv2 peer) never start or end it. A block payout waits while the node cannot be reached; an LN payout then starts its window at the last recorded tip.

After expiry, unredeemed tokens are forfeited (sats remain with operator).

### Orphan handling

The mint's node is the authority for the chain. Its tip poll deletes any recorded tip above the node's best tip, so the current height follows a reorg down, and it is always accepted, so recorded tips that fell far behind (a long outage) catch up to the node. Tips from Sv2 peers are unauthenticated: with a node configured they are only added and can never lower the recorded height. Without a node (dev only), a peer tip with a different hash at an already recorded height drops the rows above it.

If a block is reorged out (the node no longer has it on its best chain):
- Keyset moves to ORPHANED
- Tokens are bucketed
- When the next block confirms, all bucketed orphans share that block's payout
- If subsequent blocks are also orphaned, the bucket grows until confirmation

### Monitoring keyset health

```bash
# Check current keyset states via API
curl -s https://mint.yourdomain.com/v1/keysets/lifecycle | jq '.[] | {id, state, total_ehash}'

# Check for stuck keysets (CALCULATING > 24h is abnormal)
curl -s https://mint.yourdomain.com/v1/keysets/lifecycle | jq '.[] | select(.state == "Calculating")'
```

---

## 12. Upgrades

### Pre-upgrade checklist

1. **Back up the SQLite database** (CDK's cardinal rule):
   ```bash
   sqlite3 /var/lib/ehash-mint/ehash-mint.db ".backup /backup/pre-upgrade-$(date +%Y%m%d).db"
   ```

2. **Check for active melting windows** — upgrading mid-melt is safe but worth noting for rollback planning.

3. **Review changelog** — check for keyset rotation, schema migrations, or config changes.

### Upgrade procedure

```bash
# Build new version
nix build .#ehash-mint

# Stop the daemon
systemctl stop ehash-mint

# Replace binary
cp result/bin/ehash-mint /usr/local/bin/ehash-mint

# Start with new version
systemctl start ehash-mint

# Verify
journalctl -u ehash-mint -n 50 --no-pager
```

### Keyset rotation on upgrade

Keyset rotation is a guarded operation. If a new version changes the keyset derivation path, existing tokens may become unredeemable. The upgrade process must:
- Let current MELTING keysets expire naturally
- Rotate to new keysets only after old ones are fully redeemed or expired

### Rollback via deploy-rs

deploy-rs provides magic rollback: if the new version fails to respond within a timeout, the system reverts:

```bash
deploy .#your-host
```

For manual rollback: stop the daemon, restore the backed-up binary, restore the backed-up database, restart.

---

## 13. Machine Migration

Moving an ehash-mint deployment to a new machine with minimal downtime, leveraging Iroh's identity-based discovery for seamless client reconnection.

### Why Iroh makes this easy

Traditional migration requires DNS updates and client reconfiguration. With Iroh, identity = public key (not IP). Copy the key, start on the new machine, and clients auto-discover the new address.

### Stateful components to migrate

| Component | Size | Criticality |
|-----------|------|-------------|
| `iroh.key` | 32 bytes | Critical — defines NodeId |
| Sv2 authority keypair | Config | Critical — Noise auth |
| CDK SQLite DB | ~10-50 MB | Critical — token state |
| CDK mint seed | Config | Critical — keyset derivation |
| LDK data directory | ~10-50 MB | Critical — channel state |
| JDC config | Config | Required |

### Safety constraints

- **LDK channel state**: Stale monitors = counterparty can steal via revoked commitment. Two nodes running same state = both penalized. **NEVER restart old node after migration.**
- **SQLite**: After clean shutdown + WAL checkpoint, file copy is safe.
- **HTLC timeout budget**: Typical 40-144 blocks (~7-24 hours). Migration under 1 hour is well within safety.

### Migration procedure

**Phase 0: Preparation (old machine running)**

```bash
# Install binaries on new machine
scp /usr/local/bin/{ehash-mint,jd-client} new-machine:/usr/local/bin/

# Copy configuration
scp /etc/ehash/config.toml new-machine:/etc/ehash/

# Copy Iroh identity (preserves NodeId)
scp /etc/ehash/iroh.key new-machine:/etc/ehash/

# Ensure Bitcoin Core is synced on new machine

# Optional: pre-sync database for faster cutover
sqlite3 /var/lib/ehash-mint/ehash-mint.db "VACUUM INTO '/tmp/ehash-mint-presync.db'"
scp /tmp/ehash-mint-presync.db new-machine:/var/lib/ehash-mint/ehash-mint.db
```

**Phase 1: Cutover (downtime begins)**

```bash
# On OLD machine:

# 1. Stop ehash-mint gracefully
systemctl stop ehash-mint

# 2. Stop JDC
systemctl stop jd-client

# 3. Checkpoint SQLite databases
sqlite3 /var/lib/ehash-mint/ehash-mint.db "PRAGMA wal_checkpoint(TRUNCATE);"
sqlite3 /var/lib/ehash-mint/ldk-data/ldk_node.db "PRAGMA wal_checkpoint(TRUNCATE);"

# 4. Transfer final state
rsync -avz /var/lib/ehash-mint/ new-machine:/var/lib/ehash-mint/
```

**Phase 2: Start on new machine**

```bash
# On NEW machine:

# 1. Verify state files
ls /var/lib/ehash-mint/ehash-mint.db
ls /var/lib/ehash-mint/ldk-data/
ls /etc/ehash/iroh.key

# 2. Start ehash-mint
systemctl start ehash-mint

# 3. Start JDC
systemctl start jd-client
```

**Phase 3: Reconnection (automatic)**

- Iroh clients (GUI/mobile): detect drop, resolve same NodeId via discovery (~5-10s), reconnect
- Hashboards via JDC: fell back to solo mining, JDC reconnects to new mint, resumes pool mining
- Share buffer: 10,000 buffered reports drain on reconnect — no share accounting loss

**Phase 4: Cleanup (CRITICAL)**

```bash
# On OLD machine — permanently disable old services
systemctl disable --now ehash-mint jd-client

# NEVER restart the old node — channel state catastrophe
rm -rf /var/lib/ehash-mint/ldk-data/
```

### Downtime budget

| Phase | Duration | Impact |
|-------|----------|--------|
| Stop services | ~2s | Connections drop |
| WAL checkpoint | <1s | — |
| State transfer (LAN) | 2-5s | — |
| Start on new machine | 2-5s | — |
| Discovery propagation | 1-5s | — |
| Client reconnection | 5-10s | — |
| **Total (LAN)** | **~15-25s** | Hashboards mine solo, shares buffered |
| **Total (WAN)** | **~30-90s** | Same — no permanent loss |

---

## 14. Troubleshooting

| Symptom | Likely Cause | Resolution |
|---------|-------------|------------|
| LDK persistence failure (slow/timeout) | Disk I/O bottleneck, full disk | Check disk space and IOPS. Increase `TimeoutStopSec`. Move `ldk-data` to SSD. |
| SQLite WAL lock error | Multiple writers (second mint instance or backup tool using `cp`) | Ensure only one ehash-mint process runs. Use `sqlite3 .backup` for backups, never `cp`. |
| Noise handshake timeout | Key mismatch between JDC and mint, or firewall blocking :34266 | Verify `authority_public_key` in JDC config matches mint's public key. Check firewall. |
| HTTP 429 rate limit | Client making too many requests, or DoS | Check `rate_limit.global_rpm` config. If legitimate traffic, raise the limit. Check for misbehaving clients. |
| Stale chain tip (solo mode) | Bitcoin Core RPC unreachable | Verify bitcoind is running: `bitcoin-cli getblockchaininfo`. Check RPC auth (cookie or password). |
| Shares not crediting to miner | Missing `RegisterChannelPubkey`, channel_id timeout | Check that JDC sends registration within 5s of channel open. Check miner's hpub format (valid bech32m). |
| Keyset stuck in CALCULATING | Block not confirming (100 blocks) or orphaned chain | Check Bitcoin Core for reorgs. If orphaned, keyset will transition once a valid block confirms. |
| Melt fails with "insufficient liquidity" | LDK channels lack outbound capacity | Open new channels or rebalance. Check `ldk.fee_percent` budget. |
| Crash-loop on startup | Config error, missing database, permissions | Check `journalctl -u ehash-mint`. Verify config paths, file permissions, secret availability. |
| GUI/mobile can't connect | Iroh discovery delay, pair token expired, wrong NodeId | Regenerate pair token. Verify `iroh.key` is present. Check that Iroh endpoint is binding. |
| `POST /v1/iroh/pair-token` returns 404 or 401 | No `[iroh]` pair-token secret configured (404), or missing/wrong bearer secret (401) | Set `iroh.pair_token_secret_file` and send `Authorization: Bearer <secret>`. See [Iroh pairing](#iroh-pairing). |

### Diagnostic commands

```bash
# Service status
systemctl status ehash-mint

# Recent logs with context
journalctl -u ehash-mint -n 100 --no-pager

# Check if mint is listening
ss -tlnp | grep -E '(8092|34266|9735)'

# Test HTTP API
curl -s http://localhost:8092/v1/info | jq .

# Check database integrity
sqlite3 /var/lib/ehash-mint/ehash-mint.db "PRAGMA integrity_check;"

# Check keyset states
curl -s http://localhost:8092/v1/keysets/lifecycle | jq .

# Monitor share flow
journalctl -u ehash-mint -f | grep share_reported
```

---

## Glossary

| Term | Definition |
|------|-----------|
| **ehash** | Custom Cashu currency unit representing proof-of-work contribution |
| **hpub** | Bech32m-encoded compressed secp256k1 public key (miner identity) |
| **keyset** | A set of CDK signing keys tied to a specific payout period |
| **tranche** | A difficulty band that classifies shares into token tiers |
| **melt** | Burning ecash tokens to receive satoshis via Lightning |
| **quote** | A pre-paid CDK mint quote created when a valid share is reported |
| **share** | A proof-of-work submission that meets the assigned difficulty target |
| **difficulty_ratio** | share_difficulty / network_difficulty (always a tiny fraction) |
| **Noise** | Encryption protocol used for Sv2 transport (NX handshake pattern) |
| **Sv2** | Stratum V2 — binary mining protocol between miners and pools |
| **CDK** | Cashu Dev Kit — library for blind signature mint operations |
| **LDK** | Lightning Dev Kit — embedded Lightning node library |
| **Iroh** | NAT-traversing P2P QUIC transport (identity = Ed25519 key) |
| **vardiff** | Variable difficulty — pool adjusts share target to maintain constant submission rate |
| **orphan** | A block that gets reorged out of the main chain |
| **bucketing** | Combining orphaned keyset tokens into the next confirmed payout |

---

*See also: [User Guide](user-guide.md) | [Protocol Specification](../crates/ehash-spec/) | [example.config.toml](../crates/ehash-mint/example.config.toml)*
