---
title: "Renovate Bot: Git Submodules Manager + Gitea Platform Support"
source: https://docs.renovatebot.com/modules/manager/git-submodules/
type: article
tags: [automation, renovate, git-submodules, gitea, fork-sync]
created: 2026-06-17
summary: "Renovate's git-submodules manager detects .gitmodules files and creates PRs when upstream branches have new commits, with native support for self-hosted Gitea instances."
confidence: high
---

# Renovate Bot: Git Submodules Manager + Gitea Platform

Renovate has a dedicated `git-submodules` manager that detects `.gitmodules` files automatically and monitors upstream branches/tags for new commits.

## Configuration

Must be explicitly enabled (still in beta):

```json
{
  "platform": "gitea",
  "endpoint": "https://git.virginiafreedom.tech/api/v1",
  "token": "your-gitea-pat",
  "git-submodules": {
    "enabled": true
  },
  "ignoreDeps": ["path/to/excluded/submodule"]
}
```

## Required Gitea PAT Scopes

- `repo` (R/W)
- `user` (R)
- `issue` (R/W for v1.20+)
- `organization` (R for v1.20+)

## How It Works

- Uses the `git-refs` datasource to monitor upstream branches/tags for new commits
- Detects `.gitmodules` files automatically
- Creates PRs to bump submodule commit pointers when upstream advances
- Supports Forgejo as a separate platform (`platform=forgejo`)
- Can exclude specific submodules via `ignoreDeps`

## Limitations

- **Beta feature**: Grouped updates with git-submodules causes flaky updates
- **Tag-based tracking**: Setting a tag as `branch` in `.gitmodules` works but breaks `git submodule update --remote`
- **Does NOT handle rebase**: Only bumps submodule pointers; the fork rebase workflow (carrying patches) is out of scope
- **Detection only**: For forks with local patches, Renovate detects that upstream moved but cannot rebase your patches on top

## Comparison with Dependabot

Dependabot also supports git submodules (`package-ecosystem: "gitsubmodule"`) but is GitHub-only. Renovate is the only tool combining submodule detection with self-hosted Gitea support.

### Dependabot Configuration (GitHub-only)

```yaml
version: 2
updates:
  - package-ecosystem: "gitsubmodule"
    directory: "/"
    schedule:
      interval: "weekly"
```

## Practical Architecture for Fork Workflows

For projects carrying patches (like e-sharp), the recommended approach is:

1. **Renovate** for detection + PR creation on the submodule pointer in parent repo
2. **Custom Gitea Action** for the actual rebase of patches in the fork repos
3. Renovate bumps the parent after fork PRs are merged

No existing tool handles the full "detect → rebase patches → create PR" cycle for self-hosted environments.
