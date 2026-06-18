---
title: "Machine Migration via Iroh"
type: concept
tags: [migration, iroh, ldk, sv2, jdc, operations, downtime]
created: 2026-06-17
updated: 2026-06-17
confidence: high
sources:
  - 2026-06-17-iroh-identity-portability-and-migration
  - 2026-06-17-ldk-node-state-migration-safety
  - 2026-06-17-sv2-reconnection-and-jdc-fallback
  - 2026-06-17-iroh-blobs-state-transfer
  - 2026-06-17-sqlite-live-migration-techniques
---

# Machine Migration via Iroh

Moving an ehash-mint + JDC deployment to a new machine with minimal downtime, leveraging Iroh's identity-based discovery for seamless client reconnection.

## Why Iroh Makes This Easy

Traditional service migration requires DNS updates, IP reconfiguration, and client config changes. With Iroh:

- **Identity = public key** (EndpointId), not IP address
- Clients connect by NodeId — survives any IP/machine change
- Discovery auto-publishes new addresses within seconds of startup
- Relay provides immediate connectivity before direct P2P path is established

The entire migration is: copy key + state → start on new machine → clients auto-reconnect.

## Stateful Components to Migrate

| Component | Location | Size | Criticality |
|-----------|----------|------|-------------|
| Iroh identity key | `<config_dir>/iroh.key` | 32 bytes | **Critical** — defines NodeId |
| Sv2 authority keypair | `config.toml` (hex) | Config file | **Critical** — miners verify via Noise |
| CDK mint SQLite DB | `./ehash-mint.db` | ~10-50MB | **Critical** — ecash token state |
| CDK mint seed | `config.toml` or derived from authority key | Config file | **Critical** — keyset derivation |
| LDK node data | `./ldk-data/` (SQLite) | ~10-50MB | **Critical** — channel state |
| LDK node key | Within ldk-data | Part of DB | **Critical** — Lightning identity |
| JDC config | `jdc-config.toml` | Config file | Required |
| Bitcoin Core cookie | Varies | Auth file | New machine needs local bitcoind |

## Safety Constraints

### LDK Channel State (Most Critical)
- **Stale ChannelMonitor = DANGEROUS** — counterparty can steal via revoked commitment
- **Stale ChannelManager + fresh monitors = SAFE** — force-close, no fund loss
- **Two nodes running same state = CATASTROPHIC** — both penalized
- **Rule: NEVER restart old node after migration**

### HTLC Timeout Budget
- Typical `cltv_expiry_delta`: 40-144 blocks (~7-24 hours)
- Migration under 1 hour is well within safety margin
- Target: under 5 minutes total downtime

### Ecash Mint State
- SQLite DB contains all issued tokens, pending quotes, keyset state
- Stale state could allow double-spending — must be fully consistent copy
- After clean shutdown + WAL checkpoint, file copy is safe

## Migration Procedure

### Phase 0: Preparation (Old Machine Running)

```bash
# 1. Install binaries on new machine
scp target/release/{ehash-mint,jd-client} new-machine:/usr/local/bin/

# 2. Copy configuration (edit paths as needed)
scp config.toml jdc-config.toml new-machine:/etc/ehash/

# 3. Copy Iroh identity key (preserves NodeId)
scp <config_dir>/iroh.key new-machine:<config_dir>/iroh.key

# 4. Ensure Bitcoin Core is synced on new machine
# (JDC needs local template provider)

# 5. Optional: pre-sync database for faster cutover
sqlite3 ehash-mint.db "VACUUM INTO '/tmp/ehash-mint-presync.db'"
scp /tmp/ehash-mint-presync.db new-machine:/var/lib/ehash/
```

### Phase 1: Cutover (Brief Downtime Begins)

```bash
# On OLD machine:

# 1. Send Sv2 Reconnect signal (optional, signals miners to begin retry)
# This is protocol-level — done via the daemon if supported

# 2. Stop ehash-mint gracefully
systemctl stop ehash-mint
# Node::stop() disconnects peers, flushes background processor

# 3. Stop JDC
systemctl stop jd-client
# JDC downstream (hashboards) immediately falls back to solo mining (~2s)

# 4. Checkpoint SQLite databases
sqlite3 /var/lib/ehash/ehash-mint.db "PRAGMA wal_checkpoint(TRUNCATE);"
sqlite3 /var/lib/ehash/ldk-data/ldk_node.db "PRAGMA wal_checkpoint(TRUNCATE);"

# 5. Transfer final state
# Option A: rsync (simple, proven)
rsync -avz /var/lib/ehash/ new-machine:/var/lib/ehash/

# Option B: iroh-blobs (no SSH needed, verified transfer)
# Old machine serves state dir as blob collection
# New machine downloads via ticket
```

### Phase 2: Start on New Machine

```bash
# On NEW machine:

# 1. Verify state files exist
ls /var/lib/ehash/ehash-mint.db
ls /var/lib/ehash/ldk-data/
ls /etc/ehash/iroh.key

# 2. Start ehash-mint
systemctl start ehash-mint
# → Iroh endpoint binds with same NodeId
# → Publishes new address to Pkarr/DNS discovery
# → Sv2 listener accepts connections

# 3. Start JDC
systemctl start jd-client
# → Connects to local ehash-mint
# → Connects to local Bitcoin Core for templates
```

### Phase 3: Reconnection (Automatic)

- **Iroh clients** (GUI/mobile): Detect connection drop → resolve same EndpointId → find new address via discovery (~5-10s) → reconnect
- **Hashboards via JDC**: Already fell back to solo mining → JDC reconnects to new ehash-mint upstream → exits solo mode → resumes pool mining
- **Share buffer**: 10,000 buffered share reports drain to new ehash-mint on reconnect → **no share accounting loss**

### Phase 4: Verification & Cleanup

```bash
# On NEW machine:
# 1. Verify Iroh NodeId matches
cat /etc/ehash/iroh.node_id  # Should match old machine

# 2. Check Lightning channels
# Channels should show as active (or reconnecting to peers)

# 3. Monitor share reports flowing
journalctl -u ehash-mint -f | grep "share"

# On OLD machine:
# CRITICAL: Disable/remove old services permanently
systemctl disable --now ehash-mint jd-client
# NEVER restart old node — channel state catastrophe
rm /var/lib/ehash/ldk-data/  # or archive with clear "DO NOT USE" marking
```

## Downtime Budget

| Phase | Duration | Impact |
|-------|----------|--------|
| Stop services | ~2s | Connections drop |
| WAL checkpoint | <1s | — |
| State transfer (LAN) | 2-5s (100MB) | — |
| State transfer (WAN) | 10-60s | — |
| Start on new machine | 2-5s | — |
| Discovery propagation | 1-5s | — |
| Client reconnection | 5-10s | — |
| **Total (LAN)** | **~15-25s** | Hashboards mine solo, shares buffered |
| **Total (WAN)** | **~30-90s** | Same — no permanent loss |

## What Happens During Downtime

- **Hashboards**: Fall back to solo mining via JDC within ~2 seconds. Never stop hashing.
- **Share reports**: Buffered (up to 10,000) by JDC with exponential backoff retry. Drained on reconnect.
- **Lightning channels**: Peers will retry for hours. Under 5 minutes = no impact.
- **Ecash wallets**: Clients retry melt/mint operations. Timeout-based, no state corruption.
- **GUI/mobile**: Shows disconnected state, auto-reconnects when discovery resolves new address.

## Using iroh-blobs for State Transfer

Instead of rsync/scp, the state directory can be transferred via Iroh's own blob protocol:

1. Old machine: `store.blobs().add_path("/var/lib/ehash/")` → generates collection hash + ticket
2. New machine: downloads via ticket (contains old machine's EndpointId + BLAKE3 hash)
3. Verification is built-in (every chunk BLAKE3-verified)
4. Works through NAT without SSH setup

**When to prefer iroh-blobs over rsync**:
- Machines behind NATs without SSH access between them
- Want cryptographic verification without separate checksums
- Already have Iroh running on both machines

**When to prefer rsync**:
- LAN migration (rsync delta sync is faster for pre-staged copies)
- SSH already configured
- Want proven, battle-tested tooling

## Edge Cases

### Pending Lightning Payments During Migration
- Inbound HTLCs: Will timeout safely on-chain if not claimed. Sender retries.
- Outbound HTLCs: Already committed. Will resolve after new node starts and reconnects to peers.
- **Recommendation**: Avoid migrating during active payment routing. Check `ldk-node` for pending payments before stopping.

### JDC Finds a Solo Block During Migration
- If hashboard finds a block while JDC is in solo-mining fallback, JDC submits directly to Bitcoin Core
- Block reward goes to the configured coinbase output (should be the same key)
- Share accounting for that block may need manual reconciliation

### Long Migration (>30 minutes)
- Share buffer (10K reports) may overflow → spills to `/tmp/ehash-reports-fallback.log`
- File fallback captures reports for manual replay
- LDK channels still safe up to ~7 hours minimum

## See Also

- [[remote-connectivity-options]] — Iroh transport architecture
- [[json-state-persistence]] — GUI state that also needs migration
- [[ehash-deployment-playbook]] — Initial deployment patterns
