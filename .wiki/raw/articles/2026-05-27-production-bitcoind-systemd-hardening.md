---
title: "Production-ready bitcoind under systemd (alexshepherd.me)"
source: "https://alexshepherd.me/posts/production-bitcoind-service-on-systemd/"
type: articles
ingested: 2026-05-27
tags: [bitcoin-core, bitcoind, systemd, hardening, file-permissions, log-rotation]
summary: "Operator guide filling the hardening gaps the official Bitcoin Core init doc omits: dedicated user, locked-down file perms, clean ExecStop, and log rotation."
credibility: medium
---

# Production-ready bitcoind under systemd

Detailed operator guide that complements the official init doc with practical hardening.

## Key findings

- Concrete unit: `Type=simple`, `Restart=always`, `User=bitcoin`, `ExecStart=/usr/local/bin/bitcoind -datadir=/var/lib/bitcoin -conf=/etc/bitcoin.conf`, clean `ExecStop` via `bitcoin-cli stop`.
- Hardening: dedicated user with `/bin/false` shell, umask 037 → files `640`, dirs `750`; config `/etc/bitcoin.conf` owned `root:bitcoin` mode `640` so even the bitcoin user can't edit it.
- RPC: `rpcuser` + strong `rpcpassword` (32+ chars) stored in the locked-down config (alternative to cookie auth).
- Log rotation via `/etc/logrotate.d/bitcoin` (daily, 14-day retention, compression); symlinks under `/var/log/bitcoin/`.
- Gaps it does NOT cover: memory/CPU limits, pruning, txindex, backup automation.

## Relevance to e#

Provides the file-permission and clean-shutdown hygiene for the e# bitcoind unit. `ExecStop` via `bitcoin-cli stop` matters so bitcoind flushes cleanly. Combine with the systemd sandboxing directives and add resource limits the guide omits.
