---
title: "Fork Management Strategy"
category: topic
sources:
  - raw/articles/2026-06-17-git-for-windows-merging-rebase-pattern.md
  - raw/articles/2026-06-17-freebsd-vendor-branch-workflow.md
  - raw/articles/2026-06-17-android-common-kernels-fork-lifecycle.md
  - raw/articles/2026-06-17-chromium-autoroll-dependency-management.md
  - raw/articles/2026-06-17-renovate-bot-git-submodules-gitea.md
  - raw/articles/2026-06-17-llm-assisted-code-porting-rebase.md
  - raw/articles/2026-06-17-cargo-patch-failure-modes-diagnostics.md
  - raw/articles/2026-06-17-yocto-auto-upgrade-helper-patch-rebase.md
created: 2026-06-17
updated: 2026-06-17
tags: [fork-management, git-submodules, strategy, automation, llm, rebase]
aliases: [fork strategy, upstream sync strategy]
confidence: high
volatility: warm
verified: 2026-06-17
summary: "End-to-end strategy for maintaining e-sharp's 4 forked submodules: classification, automation tiers, LLM-assisted rebase workflow, verification pipeline, and sync cadence."
---

# Fork Management Strategy

> e-sharp carries 4 forked dependencies as git submodules with custom patches on top of upstream. This topic synthesizes the maintenance approach: how to detect upstream changes, when and how to rebase, how to verify correctness, and where LLM tooling fits.

## Current State

| Fork | Branch | Custom Commits | Rebase Difficulty | Classification |
|------|--------|---------------|-------------------|----------------|
| stratum | ehash-dev | 3 | Low | Manual (auto-rebaseable) |
| cdk | ehash-v0.16.x | 2 | Low | Manual (branch switch) |
| sv2-apps | ehash-dev | 15+ | High | Near-HardFork |
| mujina | main | 0 | None | Autoroll candidate |

## Strategy Layers

### Layer 1: Detection (Automated)

Weekly Gitea Actions workflow or Renovate bot checks each fork against upstream:

```
For each fork:
  1. git fetch upstream --tags
  2. Compare current base against latest upstream tag
  3. Report: N commits behind, API changes detected (cargo-semver-checks)
  4. Dry-run rebase attempt
  5. Result: clean / conflicts (list files)
```

**Tooling**: Renovate with `git-submodules` enabled for parent pointer bumps; custom Gitea Action for fork-level rebase detection.

### Layer 2: Classification-Based Response

Based on Chromium's model, respond differently to upstream changes:

| Classification | Response to Upstream Update |
|---|---|
| **Autoroll** (mujina) | Auto-bump, CI verifies, merge if green |
| **Manual-Easy** (stratum, cdk) | Detection triggers; human reviews; git rebase likely works |
| **Manual-Hard** (sv2-apps) | Detection triggers; human triages; LLM-assisted porting if structural |

### Layer 3: Execution

**For auto-rebaseable forks** (stratum, cdk):
```bash
git fetch upstream --tags
git checkout main && git reset --hard <latest-tag>
git checkout ehash-dev && git rebase main
cargo build --workspace && cargo test --workspace
git push --force-with-lease
```

**For structurally-conflicted forks** (sv2-apps):
1. Understand upstream changes (Claude Code plan mode)
2. Generate per-commit specs mapping old→new structure
3. Port each semantic unit with LLM assistance
4. Verify each port (build + tests + fresh-context review)
5. Final verification pipeline

### Layer 4: Verification

Post-rebase verification is non-negotiable regardless of method:

```bash
cargo tree -d --workspace              # No duplicate crates
cargo tree -i <fork> --workspace       # Patch is active
cargo build --workspace --all-features # Compiles
cargo test --workspace                 # Passes
```

For sv2-apps specifically: e2e tests exercising share reporting, melt flow, solo mining fallback.

## Sync Cadence

| Trigger | Action |
|---------|--------|
| Upstream tagged release | Run full detection + triage |
| Weekly cron | Check for new commits on upstream default branches |
| Pre-deployment | Verify fork pins are intentional (not accidentally stale) |
| Security advisory | Immediate sync regardless of schedule |

## Lifecycle Phases (Per Fork)

Borrowing from Android's model:

- **Active Development**: Fork is being modified; sync with upstream at tagged releases
- **Stabilization**: Fork patches are complete; sync only for bug fixes or security
- **Frozen**: Fork is stable; only critical security patches trigger sync
- **Upstreaming**: Patches being contributed back; fork delta shrinking toward zero

Current state: stratum and cdk are in **Stabilization** (patches complete, sync for upstream improvements). sv2-apps is in **Active Development** (patches still evolving). mujina is **Frozen** (no local patches, just track main).

## Fork Delta Management

The single most effective long-term strategy: **reduce fork delta by upstreaming patches**.

- stratum: 3 commits (CompressedPubKey, BIP320 mask, workspace fix) — all candidates for upstream PR
- cdk: 2 commits — check if upstream would accept
- sv2-apps: 15+ commits — too ehash-specific to upstream entirely, but infrastructure pieces (developer_mode, fallback robustness) might be accepted

Every patch upstreamed is a patch that never needs rebasing again.

## Decision Tree

```
Upstream has new release
  │
  ├─ Is this fork "Autoroll"?
  │   └─ YES → Auto-bump, CI verify, merge
  │
  ├─ Does dry-run rebase succeed?
  │   └─ YES → Rebase, verify, push
  │
  ├─ Are conflicts purely textual (context drift)?
  │   └─ YES → Manual conflict resolution, verify, push
  │
  └─ Are conflicts structural (files moved/APIs renamed)?
      └─ YES → LLM-assisted four-phase workflow
              1. Map old→new structure
              2. Spec each patch unit
              3. Port with AI assistance
              4. Verify thoroughly
```

## See Also

- [[fork-submodule-maintenance-patterns|Fork Maintenance Patterns]] — the five established industry patterns
- [[fork-sync-automation|Fork Sync Automation]] — tooling for the detection layer
- [[llm-assisted-fork-rebase|LLM-Assisted Fork Rebase]] — the AI workflow for structural conflicts
- [[cargo-patch-failure-modes|Cargo Patch Failure Modes]] — what breaks and how to detect it
- [[building-and-packaging-ehash|Building & Packaging]] — the build pipeline these forks feed
- [[cicd-pipeline|CI/CD Pipeline]] — where verification fits

## Sources

- [Git for Windows Merging-Rebase](../../raw/articles/2026-06-17-git-for-windows-merging-rebase-pattern.md)
- [FreeBSD Vendor Branch](../../raw/articles/2026-06-17-freebsd-vendor-branch-workflow.md)
- [Android Common Kernels](../../raw/articles/2026-06-17-android-common-kernels-fork-lifecycle.md)
- [Chromium AutoRoll/DEPS](../../raw/articles/2026-06-17-chromium-autoroll-dependency-management.md)
- [Renovate Bot + Gitea](../../raw/articles/2026-06-17-renovate-bot-git-submodules-gitea.md)
- [LLM-Assisted Code Porting](../../raw/articles/2026-06-17-llm-assisted-code-porting-rebase.md)
- [Cargo Patch Failure Modes](../../raw/articles/2026-06-17-cargo-patch-failure-modes-diagnostics.md)
- [Yocto Auto Upgrade Helper](../../raw/articles/2026-06-17-yocto-auto-upgrade-helper-patch-rebase.md)
