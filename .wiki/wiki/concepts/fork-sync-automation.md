---
title: "Fork Sync Automation"
category: concept
sources:
  - raw/articles/2026-06-17-renovate-bot-git-submodules-gitea.md
  - raw/articles/2026-06-17-chromium-autoroll-dependency-management.md
  - raw/articles/2026-06-17-yocto-auto-upgrade-helper-patch-rebase.md
created: 2026-06-17
updated: 2026-06-17
tags: [automation, renovate, gitea-actions, fork-sync, ci-cd]
aliases: [fork sync, automated rebase, upstream detection]
confidence: medium
volatility: warm
verified: 2026-06-17
summary: "Automating the fork sync lifecycle from upstream change detection through rebase to PR creation, with specific tooling options for self-hosted Gitea environments."
---

# Fork Sync Automation

> The fork maintenance lifecycle has two distinct automation layers: (1) detecting upstream changes and (2) rebasing local patches onto the new upstream. Existing tools only solve layer 1; layer 2 requires custom scripting or LLM tooling.

## The Two Layers

| Layer | What It Does | Solved By |
|-------|-------------|-----------|
| **Detection** | Notice upstream has new commits/tags | Renovate, Dependabot, cron scripts, Gitea mirrors |
| **Rebase** | Apply local patches onto new upstream | Custom scripts, LLM tooling, manual work |

No existing tool handles both layers end-to-end for forks carrying patches.

## Layer 1: Detection Tools

### Renovate Bot (Best fit for self-hosted Gitea)

```json
{
  "platform": "gitea",
  "endpoint": "https://git.virginiafreedom.tech/api/v1",
  "token": "...",
  "git-submodules": { "enabled": true }
}
```

- Detects `.gitmodules` automatically
- Uses `git-refs` datasource to monitor upstream
- Creates PRs to bump submodule commit pointers
- **Limitation**: Only bumps pointers — cannot rebase patches

### Dependabot (GitHub-only)

```yaml
version: 2
updates:
  - package-ecosystem: "gitsubmodule"
    directory: "/"
    schedule:
      interval: "weekly"
```

Not usable with self-hosted Gitea.

### Gitea Native Mirroring

- Pull mirrors sync branches/tags periodically
- Only available at repository creation time (migration)
- Read-only copies, not forks with patches
- Push mirrors use force push (destructive)

### Custom Cron Script

```bash
#!/bin/bash
for fork in stratum cdk sv2-apps; do
  cd /path/to/forks/$fork
  git fetch upstream --tags
  LATEST=$(git describe --tags --abbrev=0 upstream/main)
  CURRENT=$(git merge-base --is-ancestor $LATEST ehash-dev && echo "up-to-date" || echo "behind")
  if [ "$CURRENT" = "behind" ]; then
    echo "$fork is behind upstream $LATEST"
    # Create notification/issue
  fi
done
```

## Layer 2: Rebase Automation

### Chromium AutoRoll Model (Inspiration)

- Continuous monitoring → create CL → test via CI → land or close
- Three strategies: Batch (latest), N-Batch (max 20 commits), Single (one at a time)
- Failed rolls auto-close; new attempt with next revision
- "Revert first, ask questions later" on failures

### Yocto devtool Model (Closest Analog)

```bash
devtool check-upgrade-status    # Detection
devtool upgrade recipe -V ver   # Rebase patches onto new version
devtool build recipe            # Verify compilation
devtool finish recipe layer     # Commit result
```

Most directly maps to the fork rebase workflow.

### Custom Gitea Actions Workflow

```yaml
name: Fork Sync Check
on:
  schedule:
    - cron: '0 6 * * 1'  # Weekly Monday 6am
  workflow_dispatch:

jobs:
  check-upstream:
    runs-on: ubuntu-latest
    strategy:
      matrix:
        fork: [stratum, cdk, sv2-apps]
    steps:
      - uses: actions/checkout@v4
        with:
          repository: EthnTuttle/${{ matrix.fork }}
          ref: ehash-dev
          fetch-depth: 0
      
      - name: Fetch upstream
        run: |
          git remote add upstream <upstream-url>
          git fetch upstream --tags
          
      - name: Check for new tags
        run: |
          LATEST_TAG=$(git tag -l 'v*' --sort=-v:refname | head -1)
          CURRENT_BASE=$(git merge-base ehash-dev main)
          # Compare and report
          
      - name: Attempt rebase (dry run)
        run: |
          git checkout -b test-rebase ehash-dev
          if git rebase $LATEST_TAG; then
            echo "Clean rebase possible"
          else
            git rebase --abort
            echo "Conflicts detected — manual intervention needed"
          fi
```

## Recommended Architecture for e-sharp

```
┌─────────────────────────────────────────────────────┐
│  Weekly Cron (Gitea Actions)                         │
│  ┌──────────────────┐                               │
│  │ For each fork:   │                               │
│  │  1. Fetch upstream│                               │
│  │  2. Compare tags │                               │
│  │  3. Dry-run rebase│                              │
│  └────────┬─────────┘                               │
│           │                                          │
│     ┌─────▼─────┐         ┌──────────────┐         │
│     │Clean rebase│────────►│ Create PR    │         │
│     └───────────┘         └──────────────┘         │
│           │                                          │
│     ┌─────▼──────────┐    ┌──────────────┐         │
│     │Conflicts found │────►│ Create Issue │         │
│     └────────────────┘    │ with details │         │
│                            └──────────────┘         │
│                                                      │
│  After fork PRs merged:                             │
│  Renovate bumps parent submodule pins               │
└─────────────────────────────────────────────────────┘
```

## Fork Classification for Automation Decisions

| Fork | Commits | Rebase Difficulty | Automation Level |
|------|---------|-------------------|------------------|
| stratum | 3 | Low (linear rebase, auto-skip duplicates) | Full auto possible |
| cdk | 2 | Low (branch switch, no rebase needed) | Full auto possible |
| sv2-apps | 15+ | High (structural conflicts, manual porting) | Detection + dry-run only |
| mujina | 0? | None (track main) | Pull mirror or auto-bump |

## See Also

- [[fork-submodule-maintenance-patterns|Fork Maintenance Patterns]] — the five established patterns
- [[llm-assisted-fork-rebase|LLM-Assisted Fork Rebase]] — for when automation can't handle conflicts
- [[cicd-pipeline|CI/CD Pipeline]] — where sync checks fit in the pipeline
- [[cargo-patch-failure-modes|Cargo Patch Failure Modes]] — what to verify after automated rebases

## Sources

- [Renovate Bot Git Submodules + Gitea](../../raw/articles/2026-06-17-renovate-bot-git-submodules-gitea.md)
- [Chromium AutoRoll](../../raw/articles/2026-06-17-chromium-autoroll-dependency-management.md)
- [Yocto Auto Upgrade Helper](../../raw/articles/2026-06-17-yocto-auto-upgrade-helper-patch-rebase.md)
