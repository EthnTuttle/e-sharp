---
title: "Fork Submodule Maintenance Patterns"
category: concept
sources:
  - raw/articles/2026-06-17-git-for-windows-merging-rebase-pattern.md
  - raw/articles/2026-06-17-freebsd-vendor-branch-workflow.md
  - raw/articles/2026-06-17-android-common-kernels-fork-lifecycle.md
  - raw/articles/2026-06-17-chromium-autoroll-dependency-management.md
  - raw/articles/2026-06-17-yocto-auto-upgrade-helper-patch-rebase.md
created: 2026-06-17
updated: 2026-06-17
tags: [fork-management, git-submodules, rebase, upstream-sync, patterns]
aliases: [fork management, submodule maintenance, carrying patches]
confidence: high
volatility: cold
verified: 2026-06-17
summary: "Five established patterns for maintaining forked dependencies over time: merging-rebase, vendor branch, trunk+LTS fork, graduated integration, and classify+track. Maps e-sharp's two-branch convention to the broader landscape."
---

# Fork Submodule Maintenance Patterns

> When you carry patches on top of upstream dependencies vendored as git submodules, you need a sustainable maintenance pattern. The choice of pattern determines how painful each upstream sync will be and how much automation is possible.

## The Five Patterns

| Pattern | Used By | Approach | Best For |
|---------|---------|----------|----------|
| **Merging-Rebase** | Git for Windows | Rebase topic branches onto upstream, fake-merge previous state for fast-forward compatibility | Complex forks with many topics at different readiness levels |
| **Vendor Branch + Subtree Merge** | FreeBSD | Dedicated vendor/ branch mirrors upstream; subtree merge integrates | Clean separation, audit trail, multiple vendors |
| **Trunk + LTS Fork** | Android Kernels | Continuous merge from upstream into trunk; fork at LTS points; lifecycle phases | Large teams, long-lived stable branches |
| **Graduated Integration** | Git project | Four-tier branch system where patches graduate through stability levels | Patches destined for upstream acceptance |
| **Classify + Track** | Chromium | Categorize each dependency (Autoroll/Manual/Static/HardFork) with metadata | Many dependencies at different divergence levels |

## Pattern 1: Merging-Rebase (Git for Windows / shears)

The fork carries dozens of topic branches rebased onto each upstream release. Before rebasing, a fake merge (using `ours` strategy) integrates previous history, preserving fast-forward for downstream consumers.

**Key innovation**: `git rebase --rebase-merges` (contributed upstream from this workflow) allows rebasing while preserving branch structure.

**Version naming**: `v2.17.1.windows.1` — upstream tag + `.fork.<patchlevel>`.

**When to use**: Many patches at different readiness levels, downstream consumers tracking your fork branch, patches intended for eventual upstream acceptance.

## Pattern 2: Vendor Branch + Subtree Merge (FreeBSD)

Dedicated `vendor/` branches hold clean upstream snapshots. Updates use rsync + `git add -A` to capture all changes, followed by annotated tags. Integration uses `git subtree merge`.

```bash
git worktree add ../mtree vendor/NetBSD/mtree
rsync -va --del --exclude=".git" ~/upstream/ .
git add -A && git commit && git tag -a vendor/project/20260617
```

**Key principle**: "Whenever possible, contribute local changes back upstream — saves time for future conflict resolutions."

**When to use**: Need audit trail of imports, multiple vendors at different cadences, security review requirements for vendor updates.

## Pattern 3: Trunk + LTS Fork (Android Common Kernels)

Continuous merge from upstream into a trunk branch (`android-mainline`). Stable branches fork at LTS declaration points and enter lifecycle phases: Development → Stabilization → Frozen.

**Critical lesson**: The pre-2019 model (clone LTS + apply patches) was abandoned because "the significant effort to forward port and test Android patches" was unsustainable. Incremental integration through trunk replaced periodic rebasing.

**When to use**: Team large enough to handle continuous integration, fork needs long-lived stable branches, patches should upstream eventually.

## Pattern 4: Graduated Integration (Git project)

Four-tier branch system: `maint` → `master` → `next` → `seen`. Patches graduate upward through stability levels. "Merge upwards" rule: commit fixes to the oldest branch that needs them.

**Key concept**: Throw-away integration branches test interactions without becoming permanent base.

**When to use**: Patches at varying readiness levels that need different testing/stability guarantees before release.

## Pattern 5: Classify + Track (Chromium)

Each dependency gets a classification: Autoroll (automated continuous updates), Manual (owner-initiated), Static (frozen), Static.HardFork (diverged, no longer updatable from upstream).

**Key rules**:
- Hard forks must document the divergence point for vulnerability scanning
- "Do not reformat vendor code" — preserves clean diffs
- Transitive rule: if parent is HardFork, all children must be too

**When to use**: Many dependencies with varying relationships to upstream, need to track which ones can be updated and which have diverged beyond return.

## e-sharp's Current Convention

The two-branch convention (main=upstream mirror, ehash-dev=custom commits on top, rebase onto tagged releases) is a simplified version of Pattern 1 (merging-rebase without the fake-merge). It could benefit from incorporating:

1. **Android's lifecycle phases**: Classify each fork as Development (active porting), Stabilization (testing), or Frozen (no changes planned)
2. **Chromium's classification**: stratum is "Manual" (3 commits, easy rebase); sv2-apps is near "HardFork" territory (15+ commits, structural divergence)
3. **FreeBSD's upstream-first philosophy**: Actively contribute patches back to reduce fork delta
4. **Git's graduated integration**: Patches at different readiness levels could be on separate topic branches within ehash-dev

## Practical Decision Matrix

| Fork Characteristic | Recommended Approach |
|---|---|
| <5 commits, clean rebases | Simple linear rebase (current ehash-dev approach) |
| 5-20 commits, some structural conflicts | Squash + re-apply semantic units |
| >20 commits, heavy divergence | Consider upstreaming; if impossible, vendor branch model |
| Different patches at different readiness | Topic branches merged into integration branch (merging-rebase) |
| Multiple forks at different cadences | Classify + prioritize sync order by coupling |

## See Also

- [[cargo-patch-failure-modes|Cargo [patch] Failure Modes]] — what breaks when patches interact poorly
- [[llm-assisted-fork-rebase|LLM-Assisted Fork Rebase Workflow]] — using AI tools for the rebase work
- [[fork-sync-automation|Fork Sync Automation]] — tooling for detecting and automating updates
- [[ehash-deployment-playbook|e# Deployment Playbook]] — how forks fit into the deployment pipeline

## Sources

- [Git for Windows Merging-Rebase](../../raw/articles/2026-06-17-git-for-windows-merging-rebase-pattern.md)
- [FreeBSD Vendor Branch](../../raw/articles/2026-06-17-freebsd-vendor-branch-workflow.md)
- [Android Common Kernels](../../raw/articles/2026-06-17-android-common-kernels-fork-lifecycle.md)
- [Chromium AutoRoll/DEPS](../../raw/articles/2026-06-17-chromium-autoroll-dependency-management.md)
- [Yocto Auto Upgrade Helper](../../raw/articles/2026-06-17-yocto-auto-upgrade-helper-patch-rebase.md)
