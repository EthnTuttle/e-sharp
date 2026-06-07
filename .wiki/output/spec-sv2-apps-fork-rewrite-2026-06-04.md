---
title: "sv2-apps Fork Rewrite Spec: ehash Integration Points on v0.5.0"
type: spec
created: 2026-06-04
target_upstream: v0.5.0
fork_base: v0.3.3
fork_branch: ehash-dev
---

# sv2-apps Fork Rewrite Specification

This document captures the complete functional spec for our fork's modifications
to sv2-apps (`PioneerHash/sv2-apps` branch `ehash-dev`). The fork is based on
v0.3.3 (18 commits atop upstream). The target rewrite base is **v0.5.0** (251
upstream commits ahead).

## Why Rewrite Instead of Rebase

- Translator was restructured: `sv1_server.rs`, `channel.rs`,
  `channel_manager.rs` deleted and merged into their parent `mod.rs` files
- JDC `channel_manager/mod.rs` rewritten (772->1100+ lines): vardiff, share
  accounting, stable hashrate tracking, channel cleanup APIs
- `stratum-core` dependency moved from crates.io to git
- New upstream requirements: per-upstream `user_identity`, share work as `u64`,
  new channel accessor APIs, `requires_std_job` enforcement

Our fork changes are all **additive features** (not rewrites of shared logic),
making a clean port onto the new structure straightforward.

---

## v0.5.0 Structural Notes

Key differences from v0.3.3 that affect porting:

### JDMode: Global -> Instance Field

- v0.3.3: `static JD_MODE: AtomicU8` with `get_jd_mode()` / `set_jd_mode()`
- v0.5.0: `JDMode` struct (wraps `Arc<AtomicU8>`) stored as `pub mode: JDMode` on `ChannelManager`
- Access: `self.mode.is_solo_mining()`, `self.mode.is_full_template()`, `self.mode.is_coinbase_only()`
- All fork code using `get_jd_mode() == JdMode::SoloMining` becomes `self.mode.is_solo_mining()`

### Translator File Consolidation

| v0.3.3 File (deleted) | Merged Into (v0.5.0) |
|------------------------|---------------------|
| `sv1/sv1_server/sv1_server.rs` | `sv1/sv1_server/mod.rs` (1610 lines) |
| `sv1/sv1_server/channel.rs` | `sv1/sv1_server/mod.rs` |
| `sv2/channel_manager/channel_manager.rs` | `sv2/channel_manager/mod.rs` (1147 lines) |
| `sv2/channel_manager/channel.rs` | `sv2/channel_manager/mod.rs` |

### JDC ChannelManager::new() (13 params)

```rust
pub async fn new(
    config: JobDeclaratorClientConfig,
    upstream_sender: Sender<Sv2Frame>,
    upstream_receiver: Receiver<Sv2Frame>,
    jd_sender: Sender<JobDeclaration<'static>>,
    jd_receiver: Receiver<JobDeclaration<'static>>,
    tp_sender: Sender<TemplateDistribution<'static>>,
    tp_receiver: Receiver<TemplateDistribution<'static>>,
    downstream_receiver: Receiver<(DownstreamId, Mining<'static>, Option<Vec<Tlv>>)>,
    coinbase_outputs: Vec<u8>,
    supported_extensions: Vec<u16>,
    required_extensions: Vec<u16>,
    mode: JDMode,
) -> JDCResult<Self, error::ChannelManager>
```

### Pool ChannelManager::new() (7 params)

```rust
pub async fn new(
    config: PoolConfig,
    tp_sender: Sender<TemplateDistribution<'static>>,
    tp_receiver: Receiver<TemplateDistribution<'static>>,
    downstream_receiver: Receiver<(DownstreamId, Mining<'static>, Option<Vec<Tlv>>)>,
    coinbase_outputs: Vec<u8>,
    job_declarator: Option<JobDeclarator>,  // TO REMOVE
) -> PoolResult<Self, error::ChannelManager>
```

### Translator Sv1Server::new() (5 params)

```rust
pub fn new(
    listener_addr: SocketAddr,
    channel_manager_receiver: Receiver<(Mining<'static>, Option<Vec<Tlv>>)>,
    channel_manager_sender: Sender<(Mining<'static>, Option<Vec<Tlv>>)>,
    config: TranslatorConfig,
    mode: TproxyMode,
) -> Self
```

Our addition: `ehash_upstream_sender: Sender<Sv2Frame>` as 6th param.

### Share Validation Caching (JDC)

v0.5.0 added `cached_shares: HashMap<TemplateId, BinaryHeap<SharesOrderedByDiff>>`
in `ChannelManagerData`. Shares are cached pending `SetCustomMiningJob.Success`
before upstream propagation. Our ehash hook fires after local validation (before
caching), so no conflict.

### stratum-apps network_helpers (No Conflicts)

v0.5.0 has ONLY: `mod.rs`, `noise_connection.rs`, `noise_stream.rs`,
`resolve_hostname.rs`, `sv1_connection.rs`. No `transport.rs`, no
`noise_generic_stream.rs`, no `iroh/`. Our additions are purely additive.

### PayoutMode + JDS Still Active in v0.5.0

`PayoutMode` (Solo/Donate/FullDonation) in `stratum-apps/src/payout.rs` (608
lines). `jd_server_sv2` imported by pool as path dep. Feature 7 is a REMOVAL
task from v0.5.0, not porting a removal from our fork.

---

## Feature 1: ehash-mint Client (JDC)

### Purpose
Connect JDC to ehash-mint daemon over Noise TCP. Send share reports and chain
tip updates so the mint can issue ecash tokens proportional to mining work.

### Module Location
`miner-apps/jd-client/src/lib/ehash_mint/mod.rs` (new file, ~1050 lines)

### Architecture

```
                        async_channel              Noise TCP
 Share Validation ──ShareReportData──> Mint Task Loop ────────> ehash-mint daemon
   (hot path)                          (dedicated tokio)  <────
                                                        MintSetup
```

- **Non-blocking**: share validation pushes `ShareReportData` into a bounded
  channel (10,000 capacity). The mint task drains it independently.
- **Fire-and-forget**: no acknowledgment needed (shares already validated)
- **Resilient**: exponential backoff reconnect (1s->5s cap), in-memory buffer
  (10,000 reports), file fallback after 30s with full buffer

### Key Types

```rust
pub struct ShareReportData {
    pub pubkey: [u8; 33],           // miner's hpub (compressed secp256k1)
    pub share_hash: [u8; 32],       // SHA256d from share validation
    pub difficulty_ratio: f64,      // network_target / channel_target
    pub block_found: bool,
}

pub struct ChainTipUpdateData {
    pub prev_hash: [u8; 32],        // new chain tip from SetNewPrevHash
    pub height: u64,                // estimated block height
}

pub enum MintMessage {
    ShareReport(ShareReportData),
    ChainTipUpdate(ChainTipUpdateData),
}

pub enum MintMessageSender {
    Active(Sender<MintMessage>),    // ehash-mint configured
    Inactive,                       // no-op when not configured
}
```

### Wire Protocol (ehash-sv2 extension_type = 0x0100)

| Message | Type ID | Direction | Payload |
|---------|---------|-----------|---------|
| ShareReport | 0x00 | JDC->Mint | pubkey(33) + share_hash(32) + difficulty_ratio(8) |
| BlockFoundReport | 0x01 | JDC->Mint | pubkey(33) + share_hash(32) + difficulty_ratio(8) |
| RegisterChannelPubkey | 0x02 | Translator->JDC | channel_id(4) + pubkey(33) |
| ChainTipUpdate | 0x03 | JDC->Mint | prev_hash(32) + height(8) |
| MintConnectionSetup | 0x04 | Mint->JDC | coinbase_script(variable) |

### Startup Sequence

1. `EhashMintClient::new(&config)` -> creates channel + pubkey store
2. `start_mint_task(config, receiver, shutdown)` -> spawns tokio task, returns
   `oneshot::Receiver<ScriptBuf>`
3. Mint task connects via Noise, reads `MintConnectionSetup` -> extracts
   coinbase `ScriptBuf`
4. JDC awaits the oneshot (60s timeout) -> uses received script for
   `miner_coinbase_outputs` instead of static config
5. `MintMessageSender` passed to `ChannelManager::new()` for share reporting

### Integration Point: ChannelManager Construction

Pass `ehash_report_sender: ShareReportSender` to `ChannelManager::new()`. Store
it in `ChannelManagerData`. On `reset()`, preserve the sender (connection stays
open) but clear `ehash_pubkey_store` and `pending_ehash_shares`.

### Integration Point: Coinbase Script

When ehash-mint is configured, `coinbase_reward_script` in config is `Option`
(defaults to `None`). The mint-provided script from `MintConnectionSetup` takes
precedence. Fallback: use config script if mint not configured.

---

## Feature 2: hpub Registration Flow (Translator -> JDC)

### Purpose
Associate each mining channel with the miner's ehash pubkey (hpub) so share
reports include the correct payout identity.

### Flow

```
Miner (SV1)              Translator              JDC Downstream           JDC ChannelMgr
    |                        |                        |                        |
    |--mining.authorize----->|                        |                        |
    |  (username=hpub1...)   |                        |                        |
    |                        |--parse hpub from name->|                        |
    |                        |                        |                        |
    |                        |<--OpenExtChannel.Succ--|                        |
    |                        |  (channel_id assigned) |                        |
    |                        |                        |                        |
    |                        |--RegisterChannelPubkey->                        |
    |                        |  (ext_type=0x0100,     |                        |
    |                        |   channel_id, pubkey)  |----------------------->|
    |                        |                        |  store in pubkey_store  |
    |                        |                        |  flush pending shares   |
```

### Translator Side

1. In `handle_authorize()`: call `ehash_core::parse_hpub_from_username(&name)`
   to validate the hpub. Log warning if invalid but still allow connection (for
   non-ehash miners).
2. After `OpenExtendedMiningChannelSuccess` received (channel_id assigned): call
   `send_register_channel_pubkey(channel_id, pubkey)`.
3. `send_register_channel_pubkey()`: builds an `EhashMessage::RegisterChannelPubkey`
   Sv2Frame with `extension_type = 0x0100`, sends via `ehash_upstream_sender` channel.

**Translator needs**: An additional `Sender<Sv2Frame>` channel (`ehash_upstream_sender`)
passed as 6th param to `Sv1Server::new()` (after `mode: TproxyMode`). Store
directly on the `Sv1Server` struct (v0.5.0 has no separate `Sv1ServerChannelState`;
channel state lives on the struct itself).

### JDC Downstream Side

1. In frame parsing (before standard `parse_message_frame_with_tlvs`): check
   `header.ext_type_without_channel_msg() == 0x0100`. If match ->
   `handle_ehash_message()`.
2. Parse `RegisterChannelPubkey`, extract `EhashPubkey`.
3. Send `RegisterChannelPubkeyData { downstream_id, channel_id, pubkey }` via
   `ehash_sender` channel to channel manager.

**JDC Downstream needs**: `ehash_sender: Sender<RegisterChannelPubkeyData>` in
`DownstreamChannel`.

### JDC ChannelManager Side

1. In the `start()` select loop: add `handle_ehash_message()` arm that reads
   from `ehash_receiver`.
2. On receive: store pubkey in `EhashPubkeyStore`, flush any pending shares for
   that channel.

### Pending Share Buffer

When a share arrives before `RegisterChannelPubkey`:
- Buffer in `pending_ehash_shares: HashMap<(downstream_id, channel_id), PendingChannelShares>`
- `PendingChannelShares` has a deadline (`pubkey_timeout_secs`, default 5s)
- On timeout: disconnect downstream (not implemented in current fork, but spec'd)
- On pubkey arrival: flush all pending shares as normal reports

---

## Feature 3: Share Report Hook in Extended Share Validation

### Where
`channel_manager/downstream_message_handler.rs` in
`handle_submit_shares_extended()`

### Logic (after share passes validation)

```rust
// After ShareValidationResult::Valid(share_hash) or BlockFound(...)
if let Some(share_hash) = ehash_share_hash {
    let difficulty_ratio = compute_difficulty_ratio(
        extended_channel.get_target(),
        prev_hash.target,
    );

    if let Some(pubkey) = cm_data.ehash_pubkey_store.get(downstream_id, channel_id) {
        let report = ShareReportData { pubkey, share_hash, difficulty_ratio, block_found };
        cm_data.ehash_report_sender.try_send_share(report);
    } else {
        // Buffer in pending_ehash_shares
    }
}
```

### Difficulty Ratio Calculation

```rust
// network_target / channel_target using first 8 bytes as u64
let channel_val = u64::from_le_bytes(channel_target[0..8]);
let network_val = u64::from_le_bytes(network_target[0..8]);
let ratio = if channel_val == 0 { 0.001 } else { network_val as f64 / channel_val as f64 };
```

### BlockFoundReport Condition

Only set `block_found = true` when `self.mode.is_solo_mining()` (we control the
coinbase). In pool mode, block-found shares are just regular share reports.

---

## Feature 4: Chain Tip Updates

### Where
`channel_manager/template_message_handler.rs` in `handle_set_new_prev_hash()`

### Logic

```rust
// In SoloMining mode only:
if self.mode.is_solo_mining() {
    let update = ChainTipUpdateData {
        prev_hash: msg.prev_hash.to_bytes(),
        height: cm_data.estimated_block_height,
    };
    cm_data.ehash_report_sender.try_send_chain_tip(update);
    cm_data.estimated_block_height += 1;
}
```

Note: `estimated_block_height` is a counter incremented on each SetNewPrevHash.
It's an estimate since Sv2 doesn't include actual height.

---

## Feature 5: Developer Mode

### Purpose
Skip share PoW validation so simulated miners (mujina with `--force-rate`) can
submit shares for E2E testing without real hash power.

### Config Pattern (identical across all three binaries)

```toml
# Only works when compiled with: cargo build --features developer_mode
developer_mode = true
developer_mode_warning_interval_mins = 5
```

### Implementation Pattern

```rust
// Config
#[cfg(feature = "developer_mode")]
#[serde(default)]
developer_mode: bool,

// Runtime check
pub fn is_developer_mode(&self) -> bool {
    #[cfg(feature = "developer_mode")]
    { self.developer_mode }
    #[cfg(not(feature = "developer_mode"))]
    { false }
}

// In share validation:
let res = if developer_mode {
    // Generate unique hash from share metadata to avoid duplicate detection
    let mut data = Vec::with_capacity(24);
    data.extend_from_slice(&downstream_id.to_le_bytes());
    data.extend_from_slice(&channel_id.to_le_bytes());
    data.extend_from_slice(&msg.sequence_number.to_le_bytes());
    data.extend_from_slice(&msg.nonce.to_le_bytes());
    Ok(ShareValidationResult::Valid(sha256d::Hash::hash(&data)))
} else {
    channel.validate_share(msg.clone())
};
```

### Where Applied

| Binary | Location | What's Skipped |
|--------|----------|---------------|
| JDC | `downstream_message_handler.rs` (standard + extended shares) | downstream + upstream validate_share |
| Translator | `sv2/channel_manager/mod.rs` (SubmitSharesExtended) | extended channel validate_share |
| Translator | `downstream_message_handler.rs` (handle_submit) | job_id fallback to most recent valid job |
| Pool | `mining_message_handler.rs` (standard + extended shares) | validate_share |

### Periodic Warning

Rate-limited warning logged every N minutes via `AtomicU64` timestamp comparison:
```
DEVELOPER MODE ACTIVE - Share PoW validation is DISABLED. DO NOT USE IN PRODUCTION.
```

---

## Feature 6: TLV User Identity -- hpub Worker Suffix Extraction

### Where
Translator `sv1/sv1_server/mod.rs` in `handle_submit_shares()` (the TLV
construction path, guarded by `self.mode.is_non_aggregated()`)

### Logic

Instead of sending the full `user_identity` string (which contains the 62-char
bech32 hpub), extract just the worker suffix:

```rust
let worker_name = ehash_core::extract_worker_suffix(&user_identity_string)
    .map(|s| s.to_string())
    .unwrap_or_else(|| {
        // non-ehash miner: use full string if <=32 chars
        if user_identity_string.len() <= 32 && !starts_with_hpub {
            user_identity_string.clone()
        } else {
            String::new() // no TLV
        }
    });
```

The pubkey itself is already registered via `RegisterChannelPubkey`. The TLV
only carries the human-readable worker name for logging/monitoring.

---

## Feature 7: Pool Changes (Remove PayoutMode + JDS)

### Context

This is a **REMOVAL task from v0.5.0**, not porting a removal. v0.5.0 still has
`PayoutMode` (Solo/Donate/FullDonation) and embedded `jd_server_sv2` actively
integrated. We remove them because our pool is "dumb" -- it validates shares and
pays a single pool address. Ecash distribution happens via ehash-mint.

### Removals Required

| Target | What to Remove |
|--------|---------------|
| `stratum-apps/src/payout.rs` | Delete or gut (608 lines of PayoutMode logic) |
| `pool-apps/pool/Cargo.toml` | Remove `jd_server_sv2` dependency |
| `pool-apps/pool/src/lib/mod.rs` | Remove `JobDeclarator` instantiation, `jds_config` handling |
| `pool-apps/pool/src/lib/config.rs` | Remove `jds: Option<JDSPartialConfig>`, remove `pub use jd_server_sv2::config::...` |
| `pool-apps/pool/src/lib/channel_manager/mod.rs` | Remove `job_declarator: Option<JobDeclarator>` field + param from `new()` |
| `pool-apps/pool/src/lib/channel_manager/mining_message_handler.rs` | Remove `PayoutMode::try_from(user_identity)` parsing, replace `payout_mode.coinbase_outputs(...)` with static `pool_coinbase_output` |
| `pool-apps/pool/src/lib/downstream/mod.rs` | Remove `payout_mode: Option<PayoutMode>` from downstream data |
| `pool-apps/pool/src/lib/error.rs` | Remove `PayoutModeError` variant |

### Replacement Behavior

- Pool always uses a single `pool_coinbase_output` built from `coinbase_reward_script` in config
- `OpenStandardMiningChannel` handler: ignore `user_identity` for payout purposes
- Remove `job_declarator` param from `ChannelManager::new()` (reduce from 7 to 6 params)

### Config Changes
- Remove `[jds]` TOML section entirely
- Add `developer_mode` (same pattern as JDC/translator)
- `monitoring_cache_refresh_secs`: change from `Option<u64>` to `u64` with default 15

---

## Feature 8: Iroh Transport Infrastructure (stratum-apps)

### Purpose
Transport-agnostic abstraction for Sv2 connections. Adds iroh (QUIC via
libp2p-style NodeIds) alongside existing TCP+Noise.

### New Files
- `stratum-apps/src/network_helpers/transport.rs` (~860 lines) -- traits
  `Sv2Connector`/`Sv2Listener`, `TcpSv2Connector`/`TcpSv2Listener` impls,
  `PeerIdentity`, `Sv2Target`, `ConnPair<M>`, `PreferTransport` enum
- `stratum-apps/src/network_helpers/noise_generic_stream.rs` (~540 lines) --
  generic Noise stream over any `AsyncRead+AsyncWrite` (not just TcpStream)
- `stratum-apps/src/network_helpers/iroh/` (~5200 lines total):
  - `mod.rs`, `endpoint.rs`, `listener.rs`, `connector.rs`
  - `connection.rs`, `duplex.rs`, `noise_iroh_stream.rs`
  - `identity.rs`, `discovery.rs`, `admission.rs`
  - `config.rs`, `alpn.rs`, `metrics.rs`

### Integration Pattern
Feature-gated: `#[cfg(feature = "iroh-transport")]`. All app code talks to the
trait. Error enum extended with iroh-specific variants.

### Rewrite Note
This is the largest single addition (~6600 lines). It's entirely self-contained
in `stratum-apps/src/network_helpers/` with no coupling to JDC/translator/pool
internals. Port it as-is onto v0.5.0's `stratum-apps` crate.

---

## Feature 9: Fallback/Reconnection Fixes (JDC)

### Post-fallback Template Provider Restart

After JDC falls back to a new upstream and rebuilds the channel manager, the
template provider must also be restarted:

```rust
// After channel_manager re-creation in fallback handler:
channel_manager_clone = channel_manager.clone(); // update stale clone
// ... then restart template provider
let template_receiver = Sv2Tp::new(address, public_key, ...).await?;
template_receiver.start(address, cancellation_token, status_sender, task_manager).await;
```

Without this, `start_downstream_server()` uses stale pre-fallback data and gets
`FutureTemplateNotPresent` when `OpenExtendedMiningChannel` arrives.

### Translator Reconnection

- Upstream `tried_or_flagged` reset to `false` before retry loop (prevents
  skipping upstreams that succeeded previously)
- `MAX_RETRIES` increased from 3 to 30
- Retry sleep increased from 1s to 2s

---

## External Dependencies Required

| Crate | What It Provides |
|-------|-----------------|
| `ehash-core` | `EhashPubkey`, `parse_hpub_from_username()`, `extract_worker_suffix()` |
| `ehash-sv2` | Wire types: `ShareReport`, `BlockFoundReport`, `RegisterChannelPubkey`, `ChainTipUpdate`, `MintConnectionSetup`, `EhashMessage` enum, `EHASH_EXTENSION_TYPE` (0x0100), message type constants |

---

## Config Schema Summary

### JDC (`jd-client.toml`)

```toml
# coinbase_reward_script is now Optional (omit when ehash-mint configured)
# coinbase_reward_script = "..."

# SoloMining mode removed from enum (auto-detected when no upstream available)
# mode = "FULLTEMPLATE" | "COINBASEONLY"

[ehash_mint]
enabled = true
address = "127.0.0.1"
port = 23420
authority_pubkey = "..."
fallback_log_path = "/tmp/ehash-reports-fallback.log"  # optional
pubkey_timeout_secs = 5                                 # optional, default 5
```

### Translator (`translator.toml`)

```toml
[downstream_difficulty_config]
# ... existing fields ...
developer_mode = true                          # only with feature flag
developer_mode_warning_interval_mins = 5       # only with feature flag
```

### Pool (`pool.toml`)

```toml
# jds section removed entirely
# payout_mode parsing removed from user_identity
developer_mode = true                          # only with feature flag
developer_mode_warning_interval_mins = 5       # only with feature flag
```

---

## Structured Logging (ehash_json target)

Events logged as JSON on the `ehash_json` tracing target for E2E test parsing:

| Event | Key Fields |
|-------|-----------|
| `ehash.report.queued` | share_hash, pubkey, difficulty_ratio, block_found |
| `ehash.report.sent` | share_hash, block_found |
| `ehash.report.buffered` | share_hash, block_found, buffer_size |
| `ehash.connection.established` | address, buffered_count |
| `ehash.connection.failed` | address, error, retry_in_ms |
| `ehash.fallback.written` | share_hash, block_found, fallback_count |
| `ehash.pubkey.registered` | downstream_id, channel_id, pubkey |
| `ehash.setup.received` | address, script_len |
| `ehash.chain_tip.queued` | height, prev_hash |
| `ehash.chain_tip.sent` | height, prev_hash |
| `ehash.channel.full` | share_hash, block_found |

---

## Rewrite Checklist

1. [ ] Port `ehash_mint/mod.rs` as-is (self-contained, no upstream coupling)
2. [ ] Add `EhashMintConfig` to JDC config (`miner-apps/jd-client/src/lib/config.rs`)
3. [ ] Add 14th param `ehash_report_sender: MintMessageSender` to JDC `ChannelManager::new()`
4. [ ] Add `EhashPubkeyStore` + `pending_ehash_shares` + `estimated_block_height` to `ChannelManagerData`
5. [ ] Hook share reporting into `downstream_message_handler.rs` after `validate_share` (standard + extended paths)
6. [ ] Hook chain tip into `template_message_handler.rs` `handle_set_new_prev_hash` (use `self.mode.is_solo_mining()`)
7. [ ] Add `RegisterChannelPubkey` parsing to JDC downstream frame dispatch (check `ext_type` before standard parse)
8. [ ] Add `ehash_receiver` channel + handler to ChannelManager's `start()` select loop
9. [ ] Port `send_register_channel_pubkey` to translator `sv1/sv1_server/mod.rs`; add `ehash_upstream_sender` as 6th param to `Sv1Server::new()`
10. [ ] Port hpub extraction from `mining.authorize` in `sv1/sv1_server/downstream_message_handler.rs`
11. [ ] Port TLV worker suffix extraction in `handle_submit_shares` (guarded by `self.mode.is_non_aggregated()`)
12. [ ] Port developer mode (JDC + translator + pool, same `#[cfg(feature)]` pattern)
13. [ ] Port iroh transport to v0.5.0's stratum-apps (no conflicting files; purely additive)
14. [ ] REMOVE pool PayoutMode + JDS: delete `payout.rs`, remove `jd_server_sv2` dep, gut payout parsing (see Feature 7 table)
15. [ ] Port fallback fixes (template provider restart, upstream `tried_or_flagged` reset)
16. [ ] Update `Cargo.toml` deps: add `ehash-core`, `ehash-sv2`; add `iroh` + `iroh-base` behind feature gate
17. [ ] Verify coinbase script flow works with v0.5.0's `coinbase_outputs: Vec<u8>` (serialized TxOut vec)
18. [ ] On `ChannelManagerData::reset()`: preserve `ehash_report_sender` + `cached_shares`, clear pubkey store + pending shares
