# Plan: Rebase ehash-dev onto Latest Upstream Tagged Releases

## Context

All three active forks have fallen behind upstream. The fork management strategy uses a two-branch convention (`main` as upstream mirror, `ehash-dev` as linear commits on top). We'll target **stable tagged releases** rather than upstream/main HEAD for predictability.

**Target releases:**
| Fork | Current base | Target release | Gap | ehash-specific commits |
|------|-------------|----------------|-----|----------------------|
| stratum | v1.6.0 (main) | **v1.9.0** (2026-05-05) | 215 commits | 3 |
| sv2-apps | v0.3.3 (main) | **v0.4.0** (2026-05-06) | 164 commits | 15 |
| cdk | pre-v0.14 (main) | **v0.16.0** (already done on `ehash-v0.16.x`) | 224 commits | 2 |

**Key discovery**: stratum's ehash-dev has 152 commits but 149 overlap with v1.9.0 — only 3 are truly custom. CDK already has a clean `ehash-v0.16.x` branch sitting on v0.16.0 with the 2 ehash commits + upstream backports.

## Architecture Decisions

1. **Stratum**: Standard rebase. Git auto-skips 149 already-applied commits; only 3 ehash commits replay onto v1.9.0.
2. **sv2-apps**: Squash + re-apply. v0.4.0 has major restructuring (module moves to mod.rs, channel state renames to "io", field removals). Commit-by-commit rebase would cascade conflicts. Instead, port all 15 ehash changes as a semantic unit onto the new structure.
3. **CDK**: Switch submodule pin from `ehash-dev` (merge-based) to existing `ehash-v0.16.x` branch (already clean, already rebased on v0.16.0). No git work needed — just change the pin.

## Implementation Phases

### Phase 0: Pre-flight and backup

```bash
for fork in stratum sv2-apps cdk; do
  cd /home/radio/code/e-sharp/forks/$fork
  git fetch upstream --tags
  git fetch github
  git checkout ehash-dev
  git branch ehash-backup-20260603
done
```

Record current submodule pins: `git -C /home/radio/code/e-sharp submodule status`

---

### Phase 1: Rebase stratum onto v1.9.0 (LOW RISK)

**Ehash-specific commits (3):**
1. `feat(binary_sv2): add CompressedPubKey type for 33-byte compressed secp256k1 pubkeys`
2. `fix: mask BIP320 GP bits from version in SV1 mining.notify`
3. `fix(workspace): add sv1 to workspace members with explicit deps`

Steps:
1. Update main to v1.9.0: `git checkout main && git reset --hard v1.9.0`
2. Rebase: `git checkout ehash-dev && git rebase main`
   - Git auto-skips 149 patch-equivalent commits, replays only 3
3. Resolve any Cargo.toml context conflicts (version bumps)
4. Regenerate Cargo.lock if conflicted
5. Verify: `cargo build --workspace && cargo test --workspace`
6. Push: `git push github main --force-with-lease && git push github ehash-dev --force-with-lease`

**Expected result**: ehash-dev = v1.9.0 + 3 commits. Clean, minimal diff.

---

### Phase 2: Rebase sv2-apps onto v0.4.0 (HIGH RISK)

**Ehash-specific commits (15):** JDC integration, share reporting, developer_mode, solo mining, MintConnectionSetup, hpub extraction, fallback fixes.

**Upstream breaking changes in v0.4.0:**
- `sv1_server.rs` + `channel.rs` merged into `sv1_server/mod.rs`
- Channel manager contents moved into `channel_manager/mod.rs`
- Channel states renamed to "io" variants
- `status_sender` removed from channel_manager
- `remove_downstream` → `on_disconnect`
- stratum-apps bumped from 0.3.2 → 0.4.0 (needs stratum-core 0.3.0 ← provided by stratum v1.9.0)
- Various unwraps/expects replaced with proper error handling

**Strategy: Squash + re-apply**

1. Update main to v0.4.0: `git checkout main && git reset --hard v0.4.0`
2. Save full ehash semantic diff as reference:
   ```bash
   git diff main..ehash-backup-20260603 -- miner-apps/ pool-apps/ bitcoin-core-sv2/ > /tmp/ehash-sv2apps.patch
   ```
3. Create fresh branch: `git checkout -b ehash-dev-new main`
4. Port changes to new file structure, adapting to:
   - New file locations (mod.rs absorptions)
   - "io" naming for channel states
   - LoopControl pattern
   - stratum-apps 0.4.0 API
   - `on_disconnect` (was `remove_downstream`)
5. Organize into 5 logical commits:
   1. `feat: add ehash integration for JDC and translator` — base integration (mint connection, ShareReport sending, RegisterChannelPubkey, Cargo.toml patches)
   2. `feat: add developer_mode to skip share PoW validation` — pool, JDC, translator developer_mode feature flag + unique share hash generation
   3. `feat: solo mining mode with ChainTipUpdate and BlockFoundReport` — solo fallback, MintConnectionSetup, coinbase script handling
   4. `feat(translator): hpub identity extraction and TLV UserIdentity` — authorize hook, worker suffix parsing, channel pubkey registration
   5. `fix: fallback/reconnection robustness` — interrupt_wait_request safety, pool→solo transition fixes, dev mode share validation fallback
6. Verify all builds with developer_mode:
   ```bash
   cargo build --manifest-path miner-apps/Cargo.toml -p jd_client_sv2 --features developer_mode
   cargo build --manifest-path miner-apps/Cargo.toml -p translator_sv2 --features developer_mode
   cargo build --manifest-path pool-apps/Cargo.toml -p pool_sv2 --features developer_mode
   ```
7. Swap: `git branch -m ehash-dev ehash-dev-pre-rebase && git branch -m ehash-dev-new ehash-dev`
8. Push

**Critical files to port:**
- `miner-apps/jd-client/src/lib/mod.rs` — JDC main loop (mint connection, fallback, reconnection)
- `miner-apps/jd-client/src/lib/channel_manager/mod.rs` — RegisterChannelPubkey + share reporting
- `miner-apps/translator/src/lib/sv1/sv1_server/mod.rs` — hpub extraction, authorize hook (was in sv1_server.rs + channel.rs)
- `miner-apps/translator/src/lib/sv1/sv1_server/downstream_message_handler.rs` — worker suffix parsing
- `miner-apps/translator/src/lib/sv2/channel_manager/mod.rs` — ehash upstream sender
- `pool-apps/pool/src/lib/channel_manager/mining_message_handler.rs` — developer_mode bypass
- `miner-apps/Cargo.toml` — [patch] sections (keep ../../stratum/ relative paths)
- `bitcoin-core-sv2/` — interrupt_wait_request fixes (likely conflict-free)

---

### Phase 3: Switch CDK to ehash-v0.16.x (LOW RISK — verified safe)

The `ehash-v0.16.x` branch already exists with:
- Base: v0.16.0 (2026-03-31)
- +34 upstream backport commits (bug fixes cherry-picked by cashubtc)
- +2 ehash-specific commits at the top
- HEAD: `b763661f`

**API compatibility verified**: All types ehash-mint uses (`MintQuote::new()`, `MintBuilder`, `MintPayment` trait, `PaymentMethod`, `PaymentIdentifier`, `CdkLdkNode`) have identical signatures between the current pin (0.15.1) and ehash-v0.16.x (0.16.0). The only internal change is `MeltQuote::new()` gaining an `id` parameter — ehash code never calls this directly. Cargo's `[patch]` mechanism does not enforce version compatibility between git dep (advertises 0.14.0 on main) and local override.

Steps:
1. Update main to v0.16.0: `git checkout main && git reset --hard v0.16.0`
2. Keep `ehash-v0.16.x` branch name (version-based naming matches CDK's release model)
3. In e-sharp parent: `cd forks/cdk && git checkout ehash-v0.16.x`
4. Verify: `cargo check --workspace` in e-sharp root (confirms patch resolution works)
5. Push main: `git push github main --force-with-lease`

---

### Phase 4: Update parent e-sharp repo

1. Point submodules at new branch HEADs:
   ```bash
   cd forks/stratum && git checkout ehash-dev
   cd forks/sv2-apps && git checkout ehash-dev
   cd forks/cdk && git checkout ehash-v0.16.x  # or ehash-dev if renamed
   ```
2. Verify workspace-level Cargo.toml patches still resolve (path-based, should be stable)
3. Full build: `just build-all`
4. Tests: `just test`
5. Integration: `just dev-build` (builds all binaries including fork apps)
6. Commit submodule pin updates

---

### Phase 5: Cleanup

- Delete `ehash-backup-*` branches after 1 week of stability
- Delete `ehash-dev-pre-rebase` in sv2-apps
- Update `.wiki/wiki/topics/fork-management-strategy.md` sync state

## Verification

1. **Per-fork**: Each fork compiles independently with `cargo build --workspace`
2. **Cross-fork**: `just build-all` exercises the full Cargo patch chain
3. **Unit tests**: `just test`
4. **Dev binaries**: `just dev-build` confirms ehash-jdc, ehash-translator, pool_sv2 build with developer_mode
5. **E2E smoke**: `just dev` → verify miners connect, shares flow, tokens issued

## Risk Assessment (from multi-agent workflow analysis)

**Overall risk: HIGH** — primarily due to sv2-apps structural rewrite.

### Top 5 Risks

| # | Risk | Likelihood | Blast Radius | Mitigation |
|---|------|-----------|--------------|------------|
| 1 | sv2-apps ChannelManager broadcast→HashMap refactor requires rewriting ehash messaging hooks against fundamentally different architecture | Certain | Blocks entire sv2-apps rebase; JDC can't report shares | Squash+reapply file-by-file. Start with ChannelManagerIo, then start() select arm, then DownstreamIo. Test compilation incrementally. |
| 2 | Translator sv1_server file merge (channel.rs + sv1_server.rs → mod.rs) means porting ehash changes from 2 deleted files into 1 combined file with new struct layout (Sv1ServerIo) | Certain | Blocks translator compilation; miners can't connect | Read v0.4.0 mod.rs fully. Map ehash fields: ehash_upstream_sender→Sv1ServerIo, send_register_channel_pubkey→Sv1Server impl, developer_mode→Sv1Server struct |
| 3 | Trait coherence failure if [patch] sections misconfigured: binary_sv2 types from ehash-sv2 would be different crate instance than sv2-apps uses | Likely | Blocks entire e-sharp workspace build | After rebase, `cargo tree -d` to check for duplicate crate versions. Ensure all patch entries align. |
| 4 | Waker-delivery bug fix may be incompatible with v0.4.0's per-downstream channel + drain-on-drop pattern | Possible | Runtime-only; solo mining after fallback hangs or loses shares | Evaluate if bug still exists in v0.4.0 architecture (mpsc may not have same issue). May need to remove or redesign the fix. |
| 5 | Version coupling: stratum + sv2-apps must rebase atomically (stratum-core 0.3.0 vs 0.2.1) | Likely | Workspace unbuildable during transition | Do stratum first (quick), then immediately sv2-apps. Keep ability to revert both. |

### Hidden Risks

- **RUNTIME**: Broadcast→HashMap changes message ordering guarantees. Non-deterministic behavior possible if ehash depends on inter-downstream message order.
- **RUNTIME**: v0.4.0 drain-on-drop (ReceiverCleanUp) may silently drop ehash messages queued during fallback transitions.
- **RUNTIME**: CDK v0.16.0 changes SQLite pragma to synchronous=FULL — performance regression under high share rates.
- **TEST COVERAGE**: developer_mode flag could be incorrectly wired (field exists but never read) — tests pass, production fails.
- **TEST COVERAGE**: e2e_pool_solo_fallback test only checks fallback detection, not post-fallback share delivery.
- **TRAIT COHERENCE**: Misaligned patches compile fine but panic at runtime when deserializing Sv2 frames between crate instances.
- **DIAMOND DEPS**: CDK and stratum both use bitcoin 0.32/secp256k1 — a minor dep bump in one could cause diamond dependency conflicts.

### Dependency Graph

- **Stratum + sv2-apps must land together** (stratum-core version coupling)
- **CDK is fully independent** — can rebase first or last
- The workspace **cannot build in mixed state** (stratum v1.9.0 + old sv2-apps)
- Minimum atomic unit: stratum rebase → sv2-apps rebase → e-sharp patch verification

### Effort Estimate

| Scenario | Hours | Notes |
|----------|-------|-------|
| Best case | 6 | Clean cherry-picks, mechanical porting |
| Expected | 12 | Typical conflicts in sv2-apps, some API adaptation |
| Worst case | 24 | sv2-apps waker bug redesign, trait coherence debugging |

**Biggest time sink**: sv2-apps porting — 19 ehash commits onto refactored ChannelManager/Downstream architecture.

## Execution Order with Checkpoints

1. **CDK** → `cargo check` on CDK workspace, verify ehash-mint compiles against it
2. **Update e-sharp CDK refs** → `cargo check` workspace with new CDK pin
3. **Stratum** → verify CompressedPubKey in binary_sv2, BIP320 mask, sv1 member; `cargo check`
4. **sv2-apps** → verify ehash_sender/receiver in ChannelManagerIo, handle_ehash_message in start(), developer_mode in pool; unit tests
5. **e-sharp patch sections** → `cargo tree -d` for duplicates, full `cargo test --workspace`
6. **E2E tests** → share reporting, melt flow, solo mining fallback
7. **Dev environment** → `just dev`, miners connect, shares flow, tokens minted

## Rollback

```bash
cd forks/<fork>
git checkout ehash-dev
git reset --hard ehash-backup-20260603
git push github ehash-dev --force-with-lease
```
Parent repo: revert the submodule pin commit.

**Critical**: If sv2-apps rebase fails, must also revert stratum (they're version-coupled).

## Ordering

**CDK first** (independent, low risk) → **stratum** (quick, 3 commits) → **sv2-apps** (high risk, must follow stratum immediately) → **parent repo update**.
