---
title: "Playbook: Maintaining Forked Submodules with LLM Tooling"
type: playbook
created: 2026-06-17
question: "How to maintain multiple forked dependencies vendored via git submodules to stay up to date with upstream forks in a sane way using LLM tooling?"
tags: [fork-management, git-submodules, llm, automation, rebase]
---

# Playbook: Maintaining Forked Submodules with LLM Tooling

## The Question

How to maintain multiple forked dependencies vendored via git submodules to stay up to date with upstream forks in a sane way using LLM tooling?

## Key Findings

### 1. No single tool solves the full lifecycle

The fork sync lifecycle has two layers: **detection** (upstream moved) and **rebase** (port your patches). Renovate/Dependabot solve detection. Nothing off-the-shelf solves rebase for forks carrying patches. LLM tooling fills the gap for the hardest rebases.

### 2. Classify forks by maintenance posture

Not all forks need the same treatment:
- **Autoroll** (0 patches): Auto-bump, CI verifies
- **Manual-Easy** (<5 patches, linear): `git rebase` works
- **Manual-Hard** (structural conflicts): LLM-assisted porting
- **Hard-Fork** (diverged beyond repair): Document divergence point, accept maintenance burden

### 3. LLM tooling excels at "squash and re-apply" scenarios

When upstream restructures (files merged, APIs renamed), traditional rebase cascades conflicts. LLMs understand semantic intent and can port patches to new structures. The sweet spot: "not quite straightforward enough for mass refactoring, but not a complete redesign."

### 4. Upstream your patches whenever possible

Every patch accepted upstream is a patch that never needs rebasing again. This is the single most effective long-term strategy. Even partial upstreaming (infrastructure pieces, bug fixes) reduces maintenance load.

### 5. Post-rebase verification is non-negotiable

`cargo tree -d` catches duplicate crates. `cargo-semver-checks` catches API drift. 17.2% of crates violate semver at least once — you cannot trust changelogs.

## Actionable Steps

### Step 1: Set Up Detection (30 min)

Configure Renovate for the Gitea instance:
```json
{
  "platform": "gitea",
  "endpoint": "https://git.virginiafreedom.tech/api/v1",
  "git-submodules": { "enabled": true }
}
```

Or a weekly Gitea Actions workflow that fetches upstream tags and reports deltas.

### Step 2: Classify Each Fork (5 min)

| Fork | Patches | Action |
|------|---------|--------|
| stratum | 3 | Auto-rebase onto tags |
| cdk | 2 | Branch switch to new base |
| sv2-apps | 15+ | LLM-assisted porting |
| mujina | 0 | Auto-bump |

### Step 3: For Easy Forks — Script the Rebase

```bash
#!/bin/bash
FORK=$1; TAG=$2
cd forks/$FORK
git fetch upstream --tags
git checkout main && git reset --hard $TAG
git checkout ehash-dev && git rebase main
cargo build --workspace
cargo test --workspace
echo "Rebase of $FORK onto $TAG complete"
```

### Step 4: For Hard Forks — LLM Four-Phase Workflow

**Phase 1 — Understand** (Plan mode):
```
"Compare v0.3.3 and v0.4.0 of sv2-apps. Map old paths to new.
Document API renames. What structural changes happened?"
```

**Phase 2 — Spec** (Per commit):
```markdown
# Port: [feature name]
Original intent: ...
Old locations: ...
New locations: ...
API changes to adapt: ...
```

**Phase 3 — Port** (Fan-out or interactive):
```bash
claude -p "Port the change in spec-03.md to current v0.4.0 codebase.
  Adapt to new ChannelManagerIo pattern and on_disconnect API.
  Run cargo check to verify." --allowedTools "Read,Edit,Bash(cargo *)"
```

**Phase 4 — Verify**:
```bash
cargo tree -d --workspace
cargo build --workspace --all-features
cargo test --workspace
# Fresh-context review session
claude -p "Review last 5 commits. Compare against original patches.
  Check for dropped functionality or semantic drift."
```

### Step 5: Establish Sync Cadence

- **Weekly**: Check for upstream tag releases
- **On upstream release**: Triage (auto-rebase if possible, schedule LLM session if not)
- **Monthly**: Review fork deltas, identify upstreaming candidates
- **Pre-deploy**: Verify all forks are at intended pins

### Step 6: Reduce Fork Delta Over Time

For each fork, identify patches that could be upstreamed:
- Bug fixes → always upstream-able
- Generic infrastructure (developer_mode, testing harness) → likely upstream-able
- Product-specific integration (mint connection, share reporting) → keep in fork

## Examples from Industry

| Project | Scale | Key Pattern |
|---------|-------|-------------|
| Git for Windows | Dozens of patches | Merging-rebase preserves branch structure + fast-forward |
| FreeBSD | Hundreds of vendors | Vendor branches + subtree merge + annotated tags |
| Android Kernels | Thousands of patches | Trunk-based + lifecycle phases (dev→stable→frozen) |
| Chromium | ~100 deps | AutoRoll + classify (auto/manual/static/hardfork) |
| Yocto | Thousands of packages | AUH batch automation + devtool for patch rebase |

## Tools Reference

| Tool | Purpose |
|------|---------|
| Renovate | Detect upstream changes, create bump PRs (Gitea-compatible) |
| `cargo tree -d` | Detect duplicate crates from patch conflicts |
| `cargo-semver-checks` | Detect API drift before rebase |
| `cargo deny` | CI gate for version duplicates + advisories |
| Claude Code (plan mode) | Understand upstream restructuring |
| Claude Code (fan-out) | Port patches to new structure |
| Claude Code (reviewer) | Verify rebase correctness in fresh context |

## Derived Theses to Test

1. "Forks with <5 custom commits can be fully auto-rebased onto tagged releases without human intervention in >90% of cases"
2. "LLM-assisted porting reduces sv2-apps rebase time from 12-24 hours to 4-8 hours for structural conflicts"
3. "Upstreaming 2 of stratum's 3 patches eliminates the need to rebase that fork entirely"
