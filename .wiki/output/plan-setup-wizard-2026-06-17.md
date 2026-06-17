---
title: "Plan: Setup Wizard for First-Run Daemon Configuration"
type: plan
format: roadmap
sources:
  - wiki/concepts/egui-daemon-dashboard-architecture.md
  - wiki/concepts/json-state-persistence.md
  - wiki/concepts/gui-reconnection-architecture.md
  - wiki/concepts/tranche-configuration-ui-patterns.md
  - wiki/concepts/systemd-units-and-hardening.md
  - wiki/concepts/bitcoin-lightning-mint-operations.md
  - wiki/concepts/secrets-management.md
  - wiki/topics/ehash-gui-daemon-manager.md
  - output/plan-gui-features-review-roadmap-2026-06-17.md
  - output/plan-mainnet-hashboard-stack-orchestration-2026-06-13.md
generated: 2026-06-17
---

# Plan: Setup Wizard for First-Run Daemon Configuration

> Generated from [e# repo wiki](.wiki/_index.md) (10 articles consulted)

## Executive Summary

Add a guided setup wizard to the Hashboard GUI that triggers when ehash-specific daemons (ehash-mint, translator) are not detected — either because their systemd units don't exist or aren't running. The wizard discovers bitcoind (assumed already running), locates ehash binaries (Nix profile or cargo build), generates systemd user units, writes service configs, manages credentials via OS keyring, and enables+starts the stack in the correct dependency order. Lightning/wallet bootstrap is explicitly deferred to the Forge view.

## Architecture Decisions

### Decision 1: Wizard triggers on "either condition" — units missing OR not running

**Context**: The supervisor's [`detect_running()`](../crates/ehash-gui/src/supervisor/mod.rs) already checks `systemd::is_active()` for each enabled service. But it doesn't distinguish "unit file doesn't exist" from "unit exists but is inactive."

**Options considered**:
- A) Only trigger when units don't exist (fresh install)
- B) Only trigger when units exist but aren't running (stale config)
- C) Either condition — covers both fresh installs and broken/stale setups

**Decision**: Option C. The wizard shows whenever BOTH ehash-mint and translator are not actively running (regardless of why). A new `systemd::unit_exists()` check distinguishes the two states to tailor wizard messaging ("Let's get you set up" vs "Your services aren't running — reconfigure?").

**Consequences**: Need a new `systemd::unit_file_state()` helper. Wizard state machine tracks detected vs missing units separately.

### Decision 2: Binary discovery searches both Nix and Cargo paths

**Context**: No existing wiki coverage of binary discovery. Users may have binaries from `nix profile install`, NixOS module, or `cargo install`/`cargo build`.

**Options considered**:
- A) Only PATH lookup via `which`
- B) Hardcoded search list (Nix store, ~/.cargo/bin, ./target/release)
- C) `which` first, then fallback search of known paths, then manual entry

**Decision**: Option C. The wizard runs `which ehash-mint` first (covers both Nix profile and cargo-installed binaries on PATH). If not found, checks `~/.nix-profile/bin/`, `~/.cargo/bin/`, and `./target/release/`. If still not found, prompts the user to provide a path or install instructions.

**Consequences**: `BinaryDiscovery` module with async `locate_binary(name) -> Option<PathBuf>` API. Results cached in wizard state.

### Decision 3: Wizard generates systemd user units (not system units)

**Context**: [systemd-units-and-hardening](../wiki/concepts/systemd-units-and-hardening.md) covers hardened unit design. The [mainnet orchestration plan](output/plan-mainnet-hashboard-stack-orchestration-2026-06-13.md) specifies bitcoind as a `systemd --user` service. All ehash services should follow the same pattern for consistency and no-root requirement.

**Options considered**:
- A) System-level units (`/etc/systemd/system/`) — requires root
- B) User-level units (`~/.config/systemd/user/`) — no root needed, matches existing GUI model
- C) NixOS module generation — only works on NixOS

**Decision**: Option B. The wizard writes unit files to `~/.config/systemd/user/` and enables them with `systemctl --user enable`. This matches the existing `systemd.rs` module which already uses `--user` for all operations. NixOS users can skip unit generation (their units come from the module).

**Consequences**: Unit file templates as embedded strings. `systemctl --user daemon-reload` after writing. Skip step for NixOS-detected systems.

### Decision 4: 5-step wizard with role fork following the researched UX spec

**Context**: [tranche-configuration-ui-patterns](../wiki/concepts/tranche-configuration-ui-patterns.md) documents optimal wizard design: 3-5 steps, clear stepper indicator, descriptive navigation, state preservation.

**Decision**: 5 steps: (1) Welcome + role selection (Miner vs Operator), (2) Binary discovery (scoped to role), (3) bitcoind connection (Operator) or remote pool connection (Miner), (4) Service configuration + conditional iroh-tunnel, (5) Review + launch. Stepper bar at top, "← Back" / "Continue →" navigation, state preserved across steps (no data loss on back-nav). No skip button — all users complete the wizard.

### Decision 5: Credential flow uses .env file (existing pattern) not keyring

**Context**: The current `AppConfig` already has an `env_file: Option<PathBuf>` field. The [mainnet orchestration plan](output/plan-mainnet-hashboard-stack-orchestration-2026-06-13.md) describes keyring-based credentials as the full solution, but the existing codebase uses `.env` files loaded into the systemd unit via `EnvironmentFile=`.

**Decision**: For the wizard MVP, generate a `.env` file at `~/.config/ehash-gui/mainnet.env` with mode 0600 containing `BITCOIND_RPC_*` vars and the mint authority key. The wizard prompts the user for RPC credentials (or auto-detects cookie file). Keyring migration is a follow-up.

**Consequences**: Wizard writes `.env` and sets `EnvironmentFile=` in the generated unit files. File permissions enforced on write.

## Implementation Phases

### Phase 1: Detection, Wizard Trigger & Role Selection (estimated effort: 1-2 days)

**Goal**: On GUI startup, detect whether ehash-specific daemons need setup and show the wizard with a Miner/Operator role choice.

**Tasks**:
- [ ] Add `systemd::unit_file_state(unit: &str) -> UnitFileState` helper (enum: `Enabled`, `Disabled`, `NotFound`, `Error`) wrapping `systemctl --user list-unit-files --state=enabled,disabled <unit>`
- [ ] Add `detect_setup_needed()` to `Supervisor`: returns true if both ehash-mint.service AND ehash-translator.service are `NotFound` OR not active. Also checks for `~/.config/ehash-gui/setup_complete` marker (if present, wizard is suppressed).
- [ ] Add `SetupWizard` struct to a new `ui/setup_wizard.rs` module with:
  - `WizardStep` enum: `Welcome`, `Binaries`, `Connection`, `Config`, `Review`
  - `Role` enum: `Miner`, `Operator`
  - Wizard state struct holding all collected inputs across steps
- [ ] Add `setup_needed: Option<SetupWizard>` field to `EhashGui`
- [ ] In `EhashGui::new()`, after supervisor detect, check if setup is needed → initialize wizard state
- [ ] In `eframe::App::update()`, if `setup_needed.is_some()`, render wizard instead of normal Stack/Mining/Forge views
- [ ] Add `Event::SetupDetection { mint_state: UnitFileState, translator_state: UnitFileState }` for the supervisor to report detection results to the UI
- [ ] Render Step 1 (Welcome): detection summary ("We detected bitcoind running but no ehash services"), then role selector:
  - **Operator**: "I'm running a pool — set up ehash-mint + translator to issue shares to miners"
  - **Miner**: "I'm mining — set up translator + iroh-tunnel to connect to a remote pool"
- [ ] Role selection determines which services appear in subsequent steps

**Dependencies**: None
**Validation**: Launch GUI with no ehash systemd units installed. Verify wizard screen appears. Select role → verify correct service set in subsequent steps.
**Wiki grounding**: Based on [gui-reconnection-architecture](../wiki/concepts/gui-reconnection-architecture.md) startup sequence, existing `detect_running()` pattern, and Phase C "Slot Profiles" from [GUI roadmap](output/plan-gui-features-review-roadmap-2026-06-17.md).

### Phase 2: Binary Discovery (estimated effort: 1 day)

**Goal**: Locate ehash-mint and ehash-translator binaries on the system, or prompt the user for paths.

**Tasks**:
- [ ] Add `supervisor/discovery.rs` module with `locate_binary(name: &str) -> Option<PathBuf>` that searches: (1) `which` via PATH, (2) `~/.nix-profile/bin/`, (3) `/run/current-system/sw/bin/` (NixOS), (4) `~/.cargo/bin/`, (5) `./target/release/` relative to workspace root
- [ ] For each binary, validate it's executable and has a `--version` flag that responds (confirms it's the right binary, not a name collision)
- [ ] Add discovery results to `SetupWizard` state: `mint_binary: Option<PathBuf>`, `translator_binary: Option<PathBuf>`
- [ ] Render Step 2 UI: show auto-detected paths with green checkmarks, or a file picker / text input for manual entry when not found
- [ ] Add a "Refresh" button to re-run discovery
- [ ] Detect NixOS (presence of `/etc/nixos/` or `NIX_PROFILES` env) — if detected, note that units should come from the NixOS module and offer to skip unit generation

**Dependencies**: Phase 1
**Validation**: With ehash-mint installed via `cargo install`, wizard auto-detects the binary path. With binary not on PATH, wizard shows manual entry and validates the path.
**Wiki grounding**: No direct wiki source — this fills Gap 2 (binary discovery).

### Phase 3: Connection Validation — role-dependent (estimated effort: 1-2 days)

**Goal**: Validate the upstream connection based on role. Operators connect to local bitcoind; Miners connect to a remote pool over Iroh.

**Operator path — bitcoind RPC**:
- [ ] Add `supervisor/rpc_check.rs` with `check_bitcoind_rpc(url: &str, cookie_path: Option<&Path>) -> Result<BitcoindStatus>` that calls `getblockchaininfo`
- [ ] `BitcoindStatus` struct: `{ chain: String, blocks: u64, headers: u64, ibd: bool, verification_progress: f64 }`
- [ ] Render Step 3 UI: text input for RPC URL (default `http://127.0.0.1:8332`), optional cookie file path (auto-detect from `~/.bitcoin/.cookie`), "Test Connection" button
- [ ] On successful connection: show chain, sync progress, block height
- [ ] On failure: show error with suggestions (is bitcoind running? check firewall? correct port for mainnet vs testnet?)
- [ ] If bitcoind is still in IBD: warn but allow proceeding (the sync gate handles this at runtime)
- [ ] Ask: "How will miners connect to your pool?" → "Local only" (no tunnel) or "Remote miners over Iroh" (include iroh-tunnel in Phase 4)
- [ ] Store validated RPC URL and cookie path in wizard state

**Miner path — remote pool connection**:
- [ ] Render Step 3 UI: "Paste your pool's connection ticket or Node ID" — text input for Iroh ticket/node ID
- [ ] Optional relay URL override (default: use ticket's embedded relay hints)
- [ ] "Test Connection" button: attempt Iroh handshake to the remote node
- [ ] On success: show remote pool identity, confirm connection
- [ ] On failure: suggest checking the ticket, firewall, or relay availability
- [ ] Store remote node ID and relay config in wizard state

**Dependencies**: Phase 1
**Validation**: Operator: with bitcoind running, wizard connects and shows block height. Miner: with a valid pool ticket, wizard confirms reachability.
**Wiki grounding**: Based on [bitcoin-lightning-mint-operations](../wiki/concepts/bitcoin-lightning-mint-operations.md) (cookie auth, RPC patterns), [spec-iroh-unified-connectivity](output/spec-iroh-unified-connectivity-2026-06-07.md) (pairing tickets), and the sync-gate design from [mainnet orchestration plan](output/plan-mainnet-hashboard-stack-orchestration-2026-06-13.md).

### Phase 4: Unit File Generation & Config Writing — role-scoped (estimated effort: 2-3 days)

**Goal**: Generate systemd user unit files and service configuration, scoped to the selected role.

**Operator generates**:
- [ ] `ehash-mint.service`: `ExecStart=<binary_path>`, `EnvironmentFile=<env_path>`, `After=bitcoind.service`, `Restart=on-failure`, `RestartSec=5`, hardening (`ProtectSystem=strict`, `PrivateTmp=yes`, `NoNewPrivileges=yes`)
- [ ] `ehash-translator.service`: `ExecStart=<binary_path> --upstream-url <mint_sv2_addr>`, `After=ehash-mint.service`, same hardening
- [ ] `iroh-tunnel.service` (conditional — only if "Remote miners over Iroh" was selected in Step 3): generates node identity, configures relay, produces a pairing ticket to share with miners
- [ ] `.env` file at `~/.config/ehash-gui/mainnet.env` (mode 0600) with: `EHASH_MINT__BITCOIN_RPC__URL`, `EHASH_MINT__BITCOIN_RPC__COOKIE_FILE`, `EHASH_MINT__SV2__AUTHORITY_SECRET_KEY`
- [ ] ehash-mint config TOML at `~/.config/ehash-mint/config.toml` (mainnet defaults, SQLite DB path, listen ports)

**Miner generates**:
- [ ] `ehash-translator.service`: `ExecStart=<binary_path> --upstream-url <iroh_tunnel_local_addr>`, hardening
- [ ] `iroh-tunnel.service` (always — miner needs tunnel to reach remote pool): configured with remote node ID and relay hints from Step 3
- [ ] Minimal `.env` with translator-specific config (no mint secrets needed)

**Shared tasks**:
- [ ] Add `supervisor/unit_gen.rs` module with template rendering (role, binary paths, env paths as inputs)
- [ ] Write unit files to `~/.config/systemd/user/` with mode 0644
- [ ] Run `systemctl --user daemon-reload` after writing
- [ ] Run `systemctl --user enable <unit>` for each generated unit
- [ ] Render Step 4 UI: show what will be generated (unit file previews, config summary), with expandable details
- [ ] Operator: allow editing the authority key or generating a new one
- [ ] If NixOS detected: skip unit generation, show instructions for adding the NixOS module instead, but still write the config/env files

**Dependencies**: Phase 2, Phase 3
**Validation**: Operator: `systemctl --user list-unit-files | grep ehash` shows mint + translator (+ optional tunnel). Miner: shows translator + tunnel. Unit files contain correct binary paths and hardening.
**Wiki grounding**: Based on [systemd-units-and-hardening](../wiki/concepts/systemd-units-and-hardening.md) (unit template, hardening flags, ExecStop) and [secrets-management](../wiki/concepts/secrets-management.md) (EnvironmentFile pattern).

### Phase 5: Review & Launch (estimated effort: 1 day)

**Goal**: Show a summary of everything configured and start the stack in order.

**Tasks**:
- [ ] Render Step 5 UI: checklist of all configured items (binaries found, bitcoind connected, units written, config generated)
- [ ] "Launch Stack" button that:
  1. Starts ehash-mint via `systemctl --user start ehash-mint.service`
  2. Waits for it to become active (with progress indicator)
  3. Starts translator via `systemctl --user start ehash-translator.service`
  4. Reports success/failure per service
- [ ] On success: dismiss wizard, transition to normal Stack view, populate `AppConfig` with the generated paths
- [ ] On failure: show which step failed with log output, offer "Retry" or "Back" to fix config
- [ ] Save wizard completion state to `~/.config/ehash-gui/setup_complete` marker file (prevents wizard re-showing on next launch unless user explicitly resets)
- [ ] Add "Re-run Setup" option accessible from the config panel for users who want to reconfigure

**Dependencies**: Phase 4
**Validation**: Full wizard flow from fresh system → services running. Restart GUI → wizard does NOT reappear. Delete marker file → wizard reappears.
**Wiki grounding**: Based on [json-state-persistence](../wiki/concepts/json-state-persistence.md) (persistence patterns) and `ServiceId::startup_order()` for dependency-aware launch.

### Phase 6: Wizard UX Polish (estimated effort: 1-2 days)

**Goal**: Apply the researched wizard UX patterns for a polished first-run experience.

**Tasks**:
- [ ] Implement stepper bar widget: `[1 Welcome]───[2 Binaries]───[3 Bitcoind]───[4 Config]───[5 Launch]` with current step highlighted
- [ ] Descriptive navigation buttons: "← Back to Binaries" / "Continue to Configuration →" (not generic "Back"/"Next")
- [ ] State preservation: wizard state serialized to a temp file so closing+reopening GUI mid-wizard resumes where you left off
- [ ] Inline validation: check binary paths on blur (not keystroke), validate RPC URL format before "Test Connection"
- [ ] Smart defaults: pre-fill RPC URL, auto-detect cookie path, suggest standard ports
- [ ] Progress indication during async operations (connection test, unit write, service start) — spinner or progress bar
- [ ] Error states: red border on invalid fields, clear error messages below inputs, never block forward navigation silently

**Dependencies**: Phase 5
**Validation**: Complete wizard with all defaults (no manual typing needed on a standard setup). Verify ≤5 clicks from wizard start to services running.
**Wiki grounding**: Based on [tranche-configuration-ui-patterns](../wiki/concepts/tranche-configuration-ui-patterns.md) — stepper design, 3-5 steps optimal, validation timing, descriptive navigation, progress indicators.

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| systemd --user not available (Docker, WSL1, macOS) | [systemd-units-and-hardening](../wiki/concepts/systemd-units-and-hardening.md) | Detect at Phase 1; show "systemd not available" message with alternative instructions |
| Binary version mismatch (old binary, new config format) | — | Validate binary version in Phase 2; warn if version is below minimum |
| Cookie file permissions prevent reading | [bitcoin-lightning-mint-operations](../wiki/concepts/bitcoin-lightning-mint-operations.md) | Detect permission error in Phase 3; suggest `chmod g+r` or adding user to bitcoin group |
| Generated unit files conflict with NixOS-managed units | — | Detect NixOS in Phase 2; skip unit generation entirely, show module instructions |
| Authority key generation — user loses key | [secrets-management](../wiki/concepts/secrets-management.md) | Show key in wizard, prompt to back up, save to .env (later: keyring) |
| Wizard re-triggers after manual service stop | Design | Use marker file, not service state, to suppress wizard after initial setup |

## Resolved Questions

1. **Miner vs Operator mode**: Yes — the wizard's first substantive choice (after Welcome) is a role selector. "Miner" sets up translator + iroh-tunnel (connecting to a remote pool/mint). "Operator" sets up ehash-mint + translator, and optionally iroh-tunnel depending on payout configuration. This subsumes Phase C of the GUI roadmap — slot templates are generated from the wizard's role choice.

2. **Iroh tunnel in scope**: Yes — included conditionally. For **Operators**, the wizard asks how miners will connect: if remote miners over Iroh, the tunnel is set up (generate node identity, configure relay, produce a pairing ticket). If local-only mining, tunnel is skipped. For **Miners**, the tunnel is always set up (they need it to reach the remote pool).

3. **Skip wizard**: No escape hatch. All users go through the wizard on first run. The wizard is short enough (5 steps) that power users lose nothing, and it guarantees correct initial state.

4. **Upgrade handling**: Separate flow. The setup wizard is strictly for first-run bootstrapping. Config migrations triggered by version upgrades will be a distinct "upgrade migration" flow (TBD) that detects version mismatches in existing config/units and applies targeted fixes — it does not re-run the full wizard.

## Sources Consulted

- [egui Daemon Dashboard Architecture](../wiki/concepts/egui-daemon-dashboard-architecture.md) — app structure, event-driven model
- [JSON State Persistence](../wiki/concepts/json-state-persistence.md) — config/state split, startup recovery
- [GUI Reconnection Architecture](../wiki/concepts/gui-reconnection-architecture.md) — service detection at startup
- [Tranche Configuration UI Patterns](../wiki/concepts/tranche-configuration-ui-patterns.md) — wizard UX spec (stepper, steps, validation, navigation)
- [systemd Units & Hardening](../wiki/concepts/systemd-units-and-hardening.md) — unit file templates, sandboxing
- [Bitcoin/Lightning/Mint Operations](../wiki/concepts/bitcoin-lightning-mint-operations.md) — RPC auth, cookie files, sync gates
- [Secrets Management](../wiki/concepts/secrets-management.md) — EnvironmentFile pattern, credential delivery
- [ehash-gui Daemon Manager](../wiki/topics/ehash-gui-daemon-manager.md) — architecture overview
- [Plan: GUI Roadmap](output/plan-gui-features-review-roadmap-2026-06-17.md) — Phase C templates, current state audit
- [Plan: Mainnet Orchestration](output/plan-mainnet-hashboard-stack-orchestration-2026-06-13.md) — credential flow, sync gates, startup ordering
