---
title: "Yocto Auto Upgrade Helper: Automated Patch Rebase Against New Upstream"
source: https://docs.yoctoproject.org/dev/dev-manual/upgrading-recipes.html
type: article
tags: [automation, yocto, patch-management, rebase, upstream-sync]
created: 2026-06-17
summary: "Yocto's AUH and devtool represent the most mature automated patch-rebase-against-new-upstream workflow in production, managing thousands of packages with local patches."
confidence: high
---

# Yocto Auto Upgrade Helper: Automated Patch Rebase

Yocto manages thousands of upstream packages with local patches. Their tooling (AUH + devtool) represents the most mature automated patch-rebase-against-new-upstream workflow in production use.

## Three Upgrade Methods

### 1. Auto Upgrade Helper (AUH) — Fully Automated

A batch automation service that wraps `devtool upgrade`:
- Monitors upstream releases
- Generates Git commits for each upgrade
- Can email maintainers on success/failure
- Runs via cron

Usage:
```bash
upgrade-helper.py recipe_name    # single recipe
upgrade-helper.py all            # batch all recipes
```

Setup requires: dedicated build directory, Git config, optional Build History + testimage configuration.

### 2. devtool upgrade — Semi-Automated

Per-recipe tool that "updates the recipe file to the new upstream version and attempts to rebase custom patches as needed."

```bash
devtool upgrade recipe -V version
# Creates workspace, extracts source, rebases patches
devtool build recipe
# Validates compilation
devtool finish recipe layer
# Generates patch files and updates recipes
```

### 3. Manual — Full Control

Rename recipe files, update SRCREV, attempt build, fix license/patch/compatibility issues, test on hardware.

## Patch Rebase Mechanics

Both AUH and devtool:
1. Extract patches from old version
2. Apply against new upstream source
3. Resolve conflicts or flag for manual intervention
4. Build to verify compilation
5. Convert staged Git commits into patch files

## Pre-Upgrade Inspection

```bash
devtool check-upgrade-status
```

Identifies recipes lagging behind upstream — the detection phase before any rebase work.

## Key Design Decisions

- **Batch vs individual**: AUH handles batch upgrades; devtool handles one-at-a-time
- **Failure mode**: When patches fail to rebase automatically, the system flags them for manual resolution (doesn't force-apply or silently skip)
- **Finalization**: `devtool finish` converts Git commits into patch files within recipe-named subdirectories — the persistent representation of the fork delta

## Applicability

The Yocto model maps to git submodule forks:
- `devtool check-upgrade-status` → detect upstream has moved
- `devtool upgrade` → attempt rebase of custom patches
- Build verification → cargo build/test
- `devtool finish` → commit and push rebased fork
- AUH batch mode → iterate across all forks in one pass
