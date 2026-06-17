---
title: "Git for Windows: The Merging-Rebase Fork Management Pattern"
source: https://github.com/git-for-windows/build-extra/blob/HEAD/shears.sh
type: article
tags: [fork-management, git, rebase, patterns, shears]
created: 2026-06-17
summary: "Git for Windows' 'merging rebase' pattern maintains a complex fork with dozens of topic branches rebased onto every upstream release while preserving fast-forward compatibility."
confidence: high
---

# Git for Windows: The Merging-Rebase Fork Management Pattern

Git for Windows is a canonical "friendly fork" carrying dozens of Windows-specific topic branches on top of upstream Git, rebased onto every upstream release.

## The Merging-Rebase Pattern

They invented the "merging rebase" pattern: before rebasing, a fake merge (using `ours` strategy) integrates the previous history, preserving the ability to fast-forward from previous branch states. This gives rebase cleanliness while not breaking anyone tracking the branch.

### How It Works

```bash
git fetch upstream
BASE="$(git rev-parse ":/Start the merging-rebase")"
shears.sh --merging --onto upstream/HEAD $BASE
```

The `shears/*` branches reflect Git for Windows' patches rebased onto upstream integration branches, updated via automated CI builds.

### Key Design Decisions

- **Tag naming**: `v2.17.1.windows.1` (upstream version + `.windows.<patchlevel>`) making the relationship to upstream crystal clear
- **Thicket of branches**: The integration branch contains merged topic branches that must be rebased as a unit while preserving branch structure
- **Topic branch separation**: Patches at various stages of readiness are maintained as separate topic branches within the integration branch

## Technical Implementation

Originally implemented as a pure Unix shell script on top of the interactive rebase (inserting itself as the sequence editor). After years of proving robustness, it was reimplemented in C and contributed upstream as `git rebase --rebase-merges`.

## Fork Model

Git for Windows is a "friendly fork" — changes are frequently contributed back, and its release cycle closely follows Git's. Every version is tagged using a name that starts with the Git version on which it is based, with the suffix `.windows.<patchlevel>` appended. The patch level is always at least 1, given that Git for Windows always has patches on top of Git.

## Applicability

This pattern is ideal for:
- Complex forks with many topic branches at different readiness levels
- Forks that need to maintain fast-forward compatibility for downstream consumers
- Forks where patches are destined for eventual upstream acceptance
- Projects where the fork relationship needs to be visible in version naming
