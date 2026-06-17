---
title: "FreeBSD Vendor Branch Workflow"
source: https://docs.freebsd.org/en/articles/committers-guide/#vendor-imports
type: article
tags: [fork-management, vendor-branch, freebsd, git-worktree, subtree-merge]
created: 2026-06-17
summary: "FreeBSD's vendor branch model uses dedicated vendor/ branches as clean staging areas for upstream code, integrated via git subtree merge for clean separation and audit trail."
confidence: high
---

# FreeBSD Vendor Branch Workflow

FreeBSD uses dedicated `vendor/` branches as a clean staging area for upstream code, completely separate from the project's local modifications.

## Core Workflow

### Creating Vendor Branches

```bash
mkdir glorbnitz && cd glorbnitz
git init
git checkout -b vendor/glorbnitz
cp -r ~/glorbnitz/* .
git add *
git commit -m "Import GlorbNitz frobnosticator revision 3.1415"
```

### Updating Existing Vendor Imports

Uses `git worktree` for isolation (fast, lightweight, no full repo duplication):

```bash
git worktree add ../mtree vendor/NetBSD/mtree
cd ../mtree
rsync -va --del --exclude=".git" ~/git/NetBSD/usr.sbin/mtree/ .
git add -A
git status
git diff --staged
git commit -m "Vendor import of NetBSD's mtree at 2020-12-11"
git tag -a vendor/NetBSD/mtree/20201211
```

### Integration into Source Tree

Uses subtree merge to preserve both histories:

```bash
cd ../src
git subtree merge -P contrib/mtree vendor/NetBSD/mtree
```

## Key Principles

1. **Verification**: Always examine diffs before committing vendor imports
2. **Isolation**: Run configure scripts and generate files in jailed environments
3. **Documentation**: Include detailed commit messages explaining changes
4. **Upstream Contribution**: Send local modifications back when practical ("saves time for future conflict resolutions when importing updates")
5. **Tagging**: Use annotated tags with meaningful descriptions (e.g., `vendor/NetBSD/mtree/20201211`)
6. **Follow-tags**: Push with `--follow-tags` to include related tags

## Recovery When Main Advances

If push fails due to concurrent commits, recreate merge commits rather than standard rebase, preserving merge commit structure:

```bash
git checkout -B XXX YYY
git merge freebsd/main
git checkout -B YYY freebsd/main
git subtree merge -P contrib/mtree vendor/NetBSD/mtree
git checkout XXX .
git commit -c XXX~1
```

## Applicability

Best for:
- Projects needing clean separation between upstream and local modifications
- Audit trail requirements (tagged imports with dates)
- Multiple vendors being tracked independently
- Teams that need to verify imports before integration
