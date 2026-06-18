---
title: "SV2 Reconnection Behavior and JDC Solo-Mining Fallback"
source: local:forks/sv2-apps/miner-apps/jd-client/src/lib/mod.rs + local:forks/sv2-apps/miner-apps/jd-client/src/lib/ehash_mint/mod.rs + local:forks/stratum/sv2/subprotocols/common-messages/src/reconnect.rs
type: article
tags: [sv2, stratum, reconnection, jdc, fallback, solo-mining, share-buffering]
ingested: 2026-06-17
quality: 5
summary: "JDC falls back to solo mining within ~2s of upstream loss. Hashboards never stop. Share reports to ehash-mint are buffered (10,000 reports with exponential backoff). Sv2 Reconnect message enables planned maintenance signaling."
---

# SV2 Reconnection Behavior and JDC Solo-Mining Fallback

## Sv2 Protocol: Reconnect Message

- Server-initiated redirection: `Reconnect { new_host: Str0255, new_port: u16 }`
- Empty host + port 0 = "reconnect to same endpoint" (planned maintenance signal)
- Security: Message intentionally omits pool authority key — reconnection MUST verify same authority key via Noise handshake
- Protocol is **silent** on client-initiated timeouts, retry backoff, share buffering — left to implementation

## JDC Fallback Behavior (SRI Implementation)

### Connection Loss Detection
- Async channel close triggers immediate detection
- `FallbackCoordinator` token fires, entering reconnection branch

### Solo Mining Fallback (~2s transition)
- JDC immediately transitions to `SoloMining` mode when upstream fails
- **Hashboards continue mining** against locally-built templates from Bitcoin Core
- No hash rate loss during pool disconnection
- Template staleness only an issue when new Bitcoin block found (~10 min mainnet)
- As long as JDC has local Bitcoin Core providing `SetNewPrevHash`, work is never stale

### Retry Behavior
- `MAX_RETRIES = 3` per upstream
- 1-second sleep between attempts
- All configured upstreams tried sequentially before giving up
- Full re-initialization on reconnect: new ChannelManager, FallbackCoordinator, Upstream, JobDeclarator
- No session resumption — full Noise handshake + SetupConnection + OpenExtendedMiningChannel

### Integration Test Proof
- After `pool.shutdown()`, 2-second sleep is sufficient for fallback to complete
- Mining resumes immediately in solo mode
- JDC submits solutions directly to template provider (Bitcoin Core)

## ehash-mint Share Report Buffering

### Buffer Configuration
- `MAX_BUFFER_SIZE = 10,000` reports buffered in memory when ehash-mint connection is down
- `INITIAL_RETRY_DELAY_MS = 1000ms`, doubles each failure
- `MAX_RETRY_DELAY_MS = 5000ms` cap
- `WRITE_TIMEOUT = 5 seconds` per TCP write

### File Fallback
- After buffer full for `FILE_FALLBACK_AFTER_SECS = 30`, reports spill to `/tmp/ehash-reports-fallback.log`
- Provides crash-recovery safety for extended outages

### Buffer Drain on Reconnect
- When connection re-establishes, buffered reports are drained immediately
- New reports processed only after buffer is cleared
- **No share loss** for ehash-mint during migration (up to 10K reports buffered)

## Translator Proxy Behavior

- `MAX_RETRIES = 30` with 2-second sleep (more aggressive than JDC)
- Multi-upstream fallback: sequential, previously-failed upstreams flagged and skipped
- SV1 miners downstream experience service disruption (connection recreated)
- No share buffering during failover — shares during gap are lost
- `TCP_CONNECT_TIMEOUT = 5 seconds`

## Migration Implications

| Component | Behavior During Migration | Share Loss? |
|-----------|--------------------------|-------------|
| JDC → Pool | Falls back to solo mining in ~2s | Pool shares: yes (mining solo). Solo block: no loss. |
| JDC → ehash-mint | Buffered (10K reports, exponential backoff) | **No** — drained on reconnect |
| Translator → Pool | Retries 30x with 2s delay | Yes — shares during gap lost |
| SV1 miners → Translator | Reconnect 1-5s (cgminer/bfgminer default) | Yes — during reconnect gap |

## Best Practice for Planned Migration

1. Send `Reconnect` message (empty host, port 0) just before shutdown — signals downstream to begin reconnection loop
2. JDC's ~2s fallback-to-solo ensures hashboards never halt
3. ehash-mint share buffer (10K reports) means no accounting loss for migration windows under ~30 minutes
4. Maintenance window can be as short as daemon restart time
