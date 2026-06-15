---
title: "Plan: Mainnet Hashboard — Stack Orchestration with CDK-LDK Wallet as Critical Service"
type: plan
format: roadmap
sources:
  - wiki/concepts/bitcoin-lightning-mint-operations.md
  - wiki/concepts/stateful-data-backups-and-custody.md
  - wiki/concepts/secrets-management.md
  - wiki/concepts/systemd-units-and-hardening.md
  - wiki/concepts/rust-process-supervision.md
  - wiki/concepts/multi-slot-orchestration.md
  - wiki/concepts/json-state-persistence.md
  - wiki/concepts/gui-reconnection-architecture.md
  - wiki/topics/ehash-deployment-playbook.md
  - wiki/topics/ehash-gui-daemon-manager.md
generated: 2026-06-13
---

# Plan: Mainnet Hashboard — Stack Orchestration with CDK-LDK Wallet as Critical Service

> Generated from [e# repo wiki](.wiki/_index.md) (10 articles consulted)

## Executive Summary

Transform the ehash-gui supervisor from a regtest-only, hardcoded-credential launcher into a mainnet-capable stack orchestrator. The critical change: ehash-mint with LDK becomes a **wallet-bearing service** that requires graceful shutdown guarantees, credential isolation, sync-gated startup, and a "no blind restart" policy. bitcoind runs as an external user-level systemd service (Nix-managed); the GUI spawns the ehash stack (mint/JDC/translator/pool) with slot-level network configuration and delivers secrets from the OS keyring via ephemeral EnvironmentFiles — never in process args.

## Architecture Decisions

### Decision 1: bitcoind as external systemd user service (not GUI-spawned)

**Context**: [bitcoin-lightning-mint-operations](../wiki/concepts/bitcoin-lightning-mint-operations.md) documents that bitcoind needs clean `ExecStop` via `bitcoin-cli stop` for proper flush, and the mint depends on it via `After=bitcoind.service`. The GUI already supports the `shared_bitcoind` pattern per [multi-slot-orchestration](../wiki/concepts/multi-slot-orchestration.md).

**Options considered**:
- A) GUI spawns bitcoind (current regtest behavior) — couples bitcoind lifecycle to GUI
- B) External systemd user service — clean lifecycle, survives GUI exit, IBD managed independently
- C) System-level service — requires root, less appropriate for single-user desktop

**Decision**: Option B. bitcoind is provisioned via Nix home-manager as a `systemd --user` service. The GUI connects to it via RPC (cookie file or rpcauth), gates mint startup on sync readiness, but never starts/stops it.

**Consequences**: Slot config gains `bitcoind_rpc_url` and `bitcoind_cookie_path` fields. GUI removes `ServiceId::Bitcoind` from the spawned set for mainnet slots. User manages bitcoind via `systemctl --user start bitcoind`.

### Decision 2: Slot-level network configuration

**Context**: The supervisor's `service_command()` currently hardcodes `-regtest` flags. ehash-mint already has `ldk.network` config ([config.rs](../crates/ehash-mint/src/config.rs)) but the GUI doesn't parameterize it.

**Options considered**:
- A) Per-service network flags in slot config — maximum flexibility, high complexity
- B) Single `network` field per slot, applied to all services — simple, covers all cases

**Decision**: Option B. A `SlotDefinition` gains `network: Network` (enum: Regtest, Testnet, Signet, Mainnet). The `service_command()` method uses this to select flags/ports/data dirs.

**Consequences**: Regtest slots keep working unchanged. Mainnet slots omit `-regtest`, set `ldk.network = "bitcoin"`, and use standard ports when external.

### Decision 3: CDK-LDK seed from OS keyring via ephemeral EnvironmentFile

**Context**: [secrets-management](../wiki/concepts/secrets-management.md) states secrets must never land in `/nix/store` or process args. [json-state-persistence](../wiki/concepts/json-state-persistence.md) shows the existing `keyring::Entry` credential pattern.

**Options considered**:
- A) Derive from authority key (current) — couples Noise identity to fund custody
- B) File path in config — operator manages file permissions; simpler but more manual
- C) OS keyring → ephemeral EnvironmentFile — secrets in memory only during spawn

**Decision**: Option C. On spawn, the GUI reads the LDK seed (and other secrets) from the OS keyring, writes an EnvironmentFile to a tmpfs path, passes it to the child process via the spawn environment, and unlinks the file after the child confirms startup.

**Consequences**: New `CredentialSet` struct per slot keyed to `keyring::Entry` IDs. GUI gains a "configure credentials" UI per mainnet slot.

### Decision 4: No blind restart for wallet-bearing services

**Context**: [systemd-units-and-hardening](../wiki/concepts/systemd-units-and-hardening.md) warns against crash-loops for money daemons. [stateful-data-backups-and-custody](../wiki/concepts/stateful-data-backups-and-custody.md) notes that restoring LDK ChannelManager against stale monitors is **unrecoverable**.

**Options considered**:
- A) Always auto-restart — risks channel state corruption on repeated crash
- B) Never auto-restart — all crashes require manual intervention
- C) "Confirm restart" modal — crash triggers UI alert, operator decides

**Decision**: Option C for `ServiceId::EhashMint` on mainnet slots (wallet-bearing). A `RestartPolicy::RequireConfirmation` variant. Non-wallet services (JDC, translator, pool) keep `OnFailure { delay_ms: 5000, max_retries: 3 }`. On regtest slots, everything stays `OnFailure`.

**Consequences**: New `RestartPolicy::RequireConfirmation` variant. Supervisor emits `SlotEvent::RestartRequired { service, reason }`. UI renders a modal with last 20 log lines and restart/dismiss buttons.

### Decision 5: GUI-spawned services survive GUI exit (reconnection model)

**Context**: [gui-reconnection-architecture](../wiki/concepts/gui-reconnection-architecture.md) resolves this: "GUI is a client, not the process owner." Services spawn with `process_group(0)`, no `kill_on_drop`, logs to files. PID-based reconnection on next GUI launch.

**Decision**: Maintain the existing reconnection architecture. On mainnet, this is even more important — an operator closing the GUI must not kill the LDK node (which may have pending HTLCs). The only change: `save_shutdown_state()` saves additional metadata for mainnet slots (last known channel count, pending HTLCs flag).

### Decision 6: RPC sync gate before mint startup

**Context**: ehash-dev already has `getblockchaininfo` polling ([ehash-dev/services/bitcoind.rs](../crates/ehash-dev/src/services/bitcoind.rs)). The GUI must wait for IBD completion before starting the mint (LDK needs chain data).

**Decision**: Before spawning `EhashMint` on mainnet slots, the supervisor polls bitcoind's `getblockchaininfo` RPC endpoint. Gate criteria: `initialblockdownload == false && verificationprogress > 0.999`. Poll interval: 5s, timeout: none (IBD can take hours). UI shows "Waiting for bitcoind sync..." with progress bar.

## Implementation Phases

### Phase 1: Network-aware slot configuration (estimated effort: 2-3 days)

**Goal**: Slots carry a `network` field that determines service flags, ports, and data dirs.

**Tasks**:
- [ ] Add `Network` enum (Regtest, Testnet, Signet, Mainnet) to `crates/ehash-gui/src/types.rs`
- [ ] Add `network: Network` field to `SlotDefinition` in `persistence/config.rs` (default: Regtest)
- [ ] Add `bitcoind_rpc_url: Option<String>` and `bitcoind_cookie_path: Option<PathBuf>` to `SlotDefinition`
- [ ] Refactor `service_command()` to accept `&SlotDefinition` and branch on network
- [ ] Remove `ServiceId::Bitcoind` from startup order when `bitcoind_rpc_url` is set (external mode)
- [ ] Add network selector to slot config UI
- [ ] Validate that mainnet slots require `bitcoind_rpc_url` (can't spawn their own bitcoind on mainnet)

**Dependencies**: None
**Validation**: Unit test: `service_command(ServiceId::EhashMint, mainnet_slot)` produces args without `-regtest` and includes correct `--bitcoind-rpc-url`
**Wiki grounding**: Based on [multi-slot-orchestration](../wiki/concepts/multi-slot-orchestration.md) shared_bitcoind pattern and [bitcoin-lightning-mint-operations](../wiki/concepts/bitcoin-lightning-mint-operations.md)

### Phase 2: Credential management via OS keyring (estimated effort: 2-3 days)

**Goal**: Secrets delivered to services via ephemeral EnvironmentFiles, never in process args.

**Tasks**:
- [ ] Define `CredentialSet` struct: `{ authority_secret_key_id, mint_seed_id, rpc_password_id }` where each `_id` is a keyring entry name
- [ ] Add `credentials: Option<CredentialSet>` to `SlotDefinition` (required for mainnet, optional for regtest)
- [ ] Implement `write_env_file()`: reads keyring entries → writes tmpfs EnvironmentFile → returns path
- [ ] Modify `ProcessController::spawn()` to accept optional env file path; child reads `EHASH_MINT__SV2__AUTHORITY_SECRET_KEY`, `EHASH_MINT__MINT__MINT_SEED`, `EHASH_MINT__BITCOIN_RPC__PASSWORD` from environment
- [ ] Unlink env file after health check passes (or on spawn failure)
- [ ] Add "Manage credentials" UI: store/update/delete keyring entries per slot
- [ ] For regtest: allow a `CredentialSet::Insecure { inline: HashMap }` variant that passes plaintext (existing behavior) — clearly marked as dev-only

**Dependencies**: Phase 1
**Validation**: `cat /proc/<mint_pid>/cmdline` shows no secrets. `cat /proc/<mint_pid>/environ` shows `EHASH_MINT__*` vars. Env file is deleted after startup.
**Wiki grounding**: Based on [secrets-management](../wiki/concepts/secrets-management.md) (EnvironmentFile pattern) and [json-state-persistence](../wiki/concepts/json-state-persistence.md) (keyring Entry pattern)

### Phase 3: Sync-gated startup (estimated effort: 1-2 days)

**Goal**: Mint does not start until bitcoind is synced past IBD.

**Tasks**:
- [ ] Add `SyncGate` module to `supervisor/`: polls `getblockchaininfo` via JSON-RPC over HTTP
- [ ] Implement `SyncGate::wait_synced(rpc_url, cookie_path) -> Result<BlockchainInfo>`
- [ ] Emit `SlotEvent::SyncProgress { slot, progress: f64, blocks: u64, headers: u64 }` during wait
- [ ] In `start_all()`: if mainnet slot, run `SyncGate` before spawning any service that depends on bitcoind
- [ ] UI: render sync progress bar in the service list area when gate is active
- [ ] Handle RPC auth: if `cookie_path` is set, read cookie file; else use rpc credentials from keyring

**Dependencies**: Phase 1, Phase 2 (for RPC auth)
**Validation**: Start GUI with a still-syncing bitcoind. Verify mint does not launch until `verificationprogress > 0.999`.
**Wiki grounding**: Based on [bitcoin-lightning-mint-operations](../wiki/concepts/bitcoin-lightning-mint-operations.md) (bitcoind readiness) and ehash-dev's existing `getblockchaininfo` polling

### Phase 4: Graceful shutdown with LDK awareness (estimated effort: 2-3 days)

**Goal**: When stopping ehash-mint, ensure LDK channel state is fully persisted before process death.

**Tasks**:
- [ ] Audit ehash-mint's shutdown path: currently calls `noise_listener.shutdown()` but doesn't explicitly stop the LDK node. Add `ldk_node.stop().await` before exit.
- [ ] Increase `stop()` grace period for `EhashMint` on mainnet: 30s (vs 2s current) to allow LDK event drain + ChannelMonitor persistence
- [ ] Add `GracePeriod` per-service configuration to `SlotDefinition`: `grace_periods: HashMap<ServiceId, Duration>`
- [ ] Implement ordered shutdown: for mainnet, stop mujina → translator → JDC → pool, **then** ehash-mint (wallet last, dependencies first)
- [ ] On graceful GUI close: save shutdown state for all services, then stop all in order (don't just orphan)
- [ ] Add "Force kill" button in UI that bypasses grace period (with confirmation dialog on mainnet)

**Dependencies**: Phase 1
**Validation**: Start mainnet slot, open a channel, stop mint. Verify LDK storage_dir has consistent state. Restart mint, verify channel is recovered.
**Wiki grounding**: Based on [rust-process-supervision](../wiki/concepts/rust-process-supervision.md) (shutdown ordering, SIGTERM + grace), [stateful-data-backups-and-custody](../wiki/concepts/stateful-data-backups-and-custody.md) (LDK persistence contract), [systemd-units-and-hardening](../wiki/concepts/systemd-units-and-hardening.md) (TimeoutStopSec)

### Phase 5: Restart policy — no blind restart for wallet services (estimated effort: 1-2 days)

**Goal**: Wallet-bearing services require operator confirmation before restart.

**Tasks**:
- [ ] Add `RestartPolicy::RequireConfirmation` variant to `supervisor/restart_policy.rs`
- [ ] When `check_deaths()` encounters a dead service with this policy, emit `SlotEvent::RestartRequired { service, exit_code, last_log_lines: Vec<String> }`
- [ ] UI: render a modal/banner for `RestartRequired`: "ehash-mint crashed (exit code N). Review logs before restarting?" with Restart/Dismiss buttons
- [ ] Default policy per network: mainnet `EhashMint` → `RequireConfirmation`; mainnet non-wallet → `OnFailure { delay_ms: 5000, max_retries: 3 }`; regtest everything → `OnFailure { delay_ms: 2000, max_retries: 5 }`
- [ ] Persist unacknowledged restart-required state across GUI restarts (in state.json)

**Dependencies**: Phase 1, Phase 4
**Validation**: Kill ehash-mint process on a mainnet slot. GUI shows modal. Process does NOT restart until operator clicks Restart.
**Wiki grounding**: Based on [systemd-units-and-hardening](../wiki/concepts/systemd-units-and-hardening.md) (crash-loop caps) and [stateful-data-backups-and-custody](../wiki/concepts/stateful-data-backups-and-custody.md) (stale monitor = unrecoverable)

### Phase 6: bitcoind as Nix user-level systemd service (estimated effort: 1-2 days)

**Goal**: Provision bitcoind via Nix home-manager as a `systemd --user` service for the operator's local mainnet node.

**Tasks**:
- [ ] Create `nix/home-manager/bitcoind.nix` module: `systemd.user.services.bitcoind` with mainnet config
- [ ] Configure: `datadir`, `rpcauth` (generated hash, password delivered via sops/age to user session), `txindex=1`, ZMQ bindings
- [ ] Hardening: `ProtectHome=read-only`, `ReadWritePaths=<datadir>`, `NoNewPrivileges=yes`, `MemoryMax=` (appropriate for available RAM)
- [ ] ExecStop = `bitcoin-cli -datadir=<dir> stop` for clean flush
- [ ] Cookie file permissions: mode `0640`, group readable by GUI user's process
- [ ] `Restart=on-failure`, `RestartSec=30`, `StartLimitBurst=3` — bitcoind IS safe to auto-restart (no channel state, rederivable)
- [ ] Document activation: `home-manager switch`, `systemctl --user enable --now bitcoind`

**Dependencies**: None (parallel to Phases 1-5)
**Validation**: `systemctl --user status bitcoind` shows active. Cookie file readable by ehash-gui process. RPC responds to `getblockchaininfo`.
**Wiki grounding**: Based on [systemd-units-and-hardening](../wiki/concepts/systemd-units-and-hardening.md), [bitcoin-lightning-mint-operations](../wiki/concepts/bitcoin-lightning-mint-operations.md) (cookie auth, ExecStop), [nixos-deployment](../wiki/concepts/nixos-deployment.md)

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| LDK channel state corruption on unclean stop | [stateful-data-backups-and-custody](../wiki/concepts/stateful-data-backups-and-custody.md) | 30s grace period + explicit `ldk_node.stop()` + RequireConfirmation restart policy |
| Secrets in `/proc/*/cmdline` | [secrets-management](../wiki/concepts/secrets-management.md) | EnvironmentFile pattern; never pass secrets as CLI args |
| Mint starts before bitcoind synced | [bitcoin-lightning-mint-operations](../wiki/concepts/bitcoin-lightning-mint-operations.md) | SyncGate polls `getblockchaininfo` IBD flag before spawn |
| GUI crash orphans wallet service | [gui-reconnection-architecture](../wiki/concepts/gui-reconnection-architecture.md) | process_group(0), no kill_on_drop, PID reconnection on restart |
| Crash-loop hammers disk / corrupts state | [systemd-units-and-hardening](../wiki/concepts/systemd-units-and-hardening.md) | RequireConfirmation for wallet services; no auto-restart on mainnet |
| Keyring unavailable (headless, SSH session) | — | Fallback: `CredentialSet::FilePath` pointing to operator-managed secret files |
| IBD takes hours, GUI blocks | — | SyncGate is non-blocking (async poll); GUI shows progress; other slots unaffected |

## Open Questions

- **LDK `stop()` API**: Does cdk-ldk-node expose a clean shutdown method? If not, what's the equivalent (drop the `CdkLdkNode` with all pending events drained)? Needs upstream verification.
- **Pruning vs txindex**: For a mainnet node also serving LDK, is `txindex=1` required or can we use block filters? LDK gossip verification may need it.
- **Multiple mainnet slots**: Should we allow >1 mainnet slot sharing the same bitcoind? The shared_bitcoind pattern supports it, but multiple LDK nodes on one machine have port/identity conflicts.
- **Backup automation**: Should the GUI trigger periodic `sqlite3 .backup` of the CDK keyset DB? Currently out of scope but flagged.

## Sources Consulted

- [Bitcoin/Lightning/Mint Operations](../wiki/concepts/bitcoin-lightning-mint-operations.md) — bitcoind cookie auth, LDK blocking persistence, startup ordering
- [Stateful Data, Backups & Key Custody](../wiki/concepts/stateful-data-backups-and-custody.md) — three loss domains, LDK as sharpest edge, never-restore-stale rule
- [Secrets Management](../wiki/concepts/secrets-management.md) — sops-nix pattern adapted to GUI keyring, EnvironmentFile delivery
- [systemd Units & Hardening](../wiki/concepts/systemd-units-and-hardening.md) — crash-loop caps, SIGTERM handling, TimeoutStopSec, DynamicUser+StateDirectory
- [Rust Process Supervision](../wiki/concepts/rust-process-supervision.md) — shutdown ordering (reverse of startup), SIGTERM+grace+SIGKILL
- [Multi-Slot Orchestration](../wiki/concepts/multi-slot-orchestration.md) — shared_bitcoind, dependency DAG, data isolation
- [JSON State Persistence](../wiki/concepts/json-state-persistence.md) — credential_id pattern, atomic writes, startup recovery
- [GUI Reconnection Architecture](../wiki/concepts/gui-reconnection-architecture.md) — GUI as client, daemons survive death
- [e# Deployment Playbook](../wiki/topics/ehash-deployment-playbook.md) — Nix-native path, three loss domains
- [ehash-gui Daemon Manager](../wiki/topics/ehash-gui-daemon-manager.md) — architecture overview, resolved questions
