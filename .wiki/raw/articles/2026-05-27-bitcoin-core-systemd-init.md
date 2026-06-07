---
title: "Bitcoin Core doc/init.md — systemd unit, users, RPC auth (official)"
source: "https://github.com/bitcoin/bitcoin/blob/master/doc/init.md"
type: articles
ingested: 2026-05-27
tags: [bitcoin-core, bitcoind, systemd, rpc-auth, cookie-auth, service-management]
summary: "Official Bitcoin Core init docs: the canonical bitcoind.service unit, dedicated bitcoin user model, standard paths, and cookie-vs-rpcauth choice the mint's RPC integration depends on."
credibility: high
---

# Bitcoin Core doc/init.md

Official Bitcoin Core repo docs — authoritative baseline for the bitcoind systemd unit.

## Key findings

- Ships a canonical systemd unit at `contrib/init/bitcoind.service`; install to `/usr/lib/systemd/system` (or `/lib/systemd/system` on Debian/Ubuntu), then `systemctl daemon-reload`/`enable`.
- Assumes a dedicated `bitcoin` user and group exist first; PID dir and data dir must both be owned by that user/group.
- Standard paths: binary `/usr/bin/bitcoind`, config `/etc/bitcoin/bitcoin.conf`, data `/var/lib/bitcoind`, PID `/run/bitcoind/bitcoind.pid`.
- **RPC auth:** with no password set, bitcoind uses a **cookie file** (`-rpccookiefile`, perms via `-rpccookieperms`); alternatively set `rpcauth` in config. Cookie auth is the default and simplest for a co-located mint.
- systemd-managed dirs get mode `710`. Note: **`datadir` cannot be overridden in the config file** with the stock systemd unit (command-line precedence).

## Relevance to e#

In solo mode the mint talks to bitcoind via RPC (`[bitcoin_rpc]`). The simplest secure pattern is cookie auth with the mint reading the cookie file (co-located host), avoiding a plaintext password in the mint config. Order the mint `After=bitcoind.service`.
