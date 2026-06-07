---
title: "Bitcoin / Lightning / Mint Operations"
category: concept
sources:
  - raw/articles/2026-05-27-bitcoin-core-systemd-init.md
  - raw/articles/2026-05-27-production-bitcoind-systemd-hardening.md
  - raw/repos/2026-05-27-cdk-mintd-deployment.md
  - raw/articles/2026-05-27-ldk-channelmanager-persistence.md
created: 2026-05-27
updated: 2026-05-27
tags: [bitcoind, cashu, cdk, ldk, lightning, mint-operations, rpc-auth, keyset-rotation]
aliases: [running bitcoind, cdk mint ops, ldk node ops]
confidence: high
volatility: warm
verified: 2026-05-27
summary: "Operating the three stateful services behind ehash-mint in production: bitcoind (systemd unit, cookie vs rpcauth), the embedded CDK mint (config, postgres-over-sqlite, keyset-rotation hazard), and the LDK node (blocking ChannelMonitor persistence)."
---

# Bitcoin / Lightning / Mint Operations

> `ehash-mint` is a custodial Cashu mint that, depending on mode, also drives `bitcoind` (via RPC) and an embedded LDK Lightning node (for melt payouts). Each is a stateful money-handling service with its own operational contract. This article covers running them; their data-durability concerns are detailed in [[stateful-data-backups-and-custody|Stateful Data, Backups & Key Custody]] ([Stateful Data, Backups & Key Custody](../concepts/stateful-data-backups-and-custody.md)).

## bitcoind

Bitcoin Core ships a canonical systemd unit (`contrib/init/bitcoind.service`). The standard layout assumes a dedicated `bitcoin` user/group, binary `/usr/bin/bitcoind`, config `/etc/bitcoin/bitcoin.conf`, data `/var/lib/bitcoind`. For **RPC auth**, the simplest co-located pattern is the **cookie file** (default; `-rpccookiefile`, `-rpccookieperms`) — the mint reads the cookie rather than holding a plaintext password. The alternative is `rpcauth`/`rpcpassword` (32+ chars) in a config locked to `root:bitcoin` mode `640` so even the bitcoin user can't edit it. Operator hygiene the official docs omit: dedicated user with `/bin/false` shell, umask 037, a clean `ExecStop` via `bitcoin-cli stop` (so bitcoind flushes), and log rotation. Order `ehash-mint After=bitcoind.service`. Note the stock unit ignores `datadir` set in config (command-line precedence).

## The embedded CDK mint

`ehash-mint` wraps the CDK mint (`cdk-mintd`), so CDK's deployment knobs apply (mapped onto the `EHASH_MINT__` scheme). Production signals from CDK:

- **Database**: CDK recommends **postgres over sqlite for production** (durability + concurrency). e#'s default is SQLite — viable for small deployments but worth revisiting at scale.
- **Keyset rotation**: rotating keysets while old tokens are outstanding is a correctness hazard. CDK exposes `use_keyset_v2` (forces V2 + rotates V1 on startup) and manual `rotate-next-keyset`. e#'s keyset-lifecycle state in SQLite is the analog — treat rotation as a careful, backed-up operation.
- **Lightning backend**: `ldk-node` is CDK's embedded/testing backend; CLN/LND are alternatives taking a fee % (default 2%). For mainnet, set `bitcoin_network = mainnet`.
- **Upgrades**: CDK's explicit rule is **back up the DB before upgrading**.

## The LDK Lightning node

When the mint runs LDK for melt payouts, the single most important constraint is the **`Persist` trait**: `ChannelMonitor`/`ChannelMonitorUpdate` must be durably written to disk **before the method returns**, or funds can be lost. Persistence is **blocking by design** — payments stall until the write completes, preventing state-ahead-of-storage loss. On restart, monitors must be fed to the `ChannelManager` and synced to chain; **restoring a `ChannelManager` against stale/mismatched monitors is unrecoverable**. This makes the LDK `storage_dir` the highest-risk data in the stack (see backups article).

## Network exposure

The Cashu HTTP API (:8092) can sit behind a reverse proxy with TLS; the Sv2 Noise listener (:34266) and the RPC ports must be firewalled off the public surface — see [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md)).

## See Also

- [[stateful-data-backups-and-custody|Stateful Data, Backups & Key Custody]] ([Stateful Data, Backups & Key Custody](../concepts/stateful-data-backups-and-custody.md)) — the durability contract for each of these services
- [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md)) — running each as a hardened unit with ordering
- [[secrets-management|Secrets Management]] ([Secrets Management](../concepts/secrets-management.md)) — RPC creds and mint seed custody
- [[reverse-proxy-and-network-exposure|Reverse Proxy & Network Exposure]] ([Reverse Proxy & Network Exposure](../concepts/reverse-proxy-and-network-exposure.md)) — what to expose vs firewall
- [[bolt12-vs-lnurl-receive-rails|BOLT12 vs LNURL Receive Rails]] ([BOLT12 vs LNURL Receive Rails](../concepts/bolt12-vs-lnurl-receive-rails.md)) — the mint's payment-receiving rails
- [[lnurl-payments-implementation-rust|LNURL-pay Implementation in Rust]] ([LNURL-pay Implementation in Rust](../concepts/lnurl-payments-implementation-rust.md)) — adding LNURL alongside the existing BOLT12 offer
- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md))
- [[ehash-lnurl-payment-receiving|e# LNURL Payment-Receiving Playbook]] ([e# LNURL Payment-Receiving Playbook](../topics/ehash-lnurl-payment-receiving.md))

## Sources

- [Bitcoin Core doc/init.md](../../raw/articles/2026-05-27-bitcoin-core-systemd-init.md) — canonical bitcoind unit, cookie vs rpcauth
- [Production-ready bitcoind under systemd](../../raw/articles/2026-05-27-production-bitcoind-systemd-hardening.md) — file perms, clean ExecStop, log rotation
- [CDK cdk-mintd deployment](../../raw/repos/2026-05-27-cdk-mintd-deployment.md) — config, postgres-over-sqlite, keyset rotation, backup-before-upgrade
- [LDK ChannelManager & persistence](../../raw/articles/2026-05-27-ldk-channelmanager-persistence.md) — blocking ChannelMonitor persistence rules
