---
title: "Chromium/Skia AutoRoll and DEPS Dependency Management"
source: https://skia.googlesource.com/buildbot/+/refs/heads/main/autoroll/README.md
type: article
tags: [automation, chromium, autoroll, dependency-management, fork-sync]
created: 2026-06-17
summary: "Chromium's AutoRoll system continuously monitors child projects and creates CLs to update dependency pins, with three rolling strategies and automatic failure handling."
confidence: high
---

# Chromium/Skia AutoRoll and DEPS Dependency Management

## AutoRoll Architecture

The AutoRoll system "creates and manages DEPS rolls of a child project (e.g. Skia) into a parent project (e.g. Chrome)" — fully automated CL creation.

### Rolling Strategies

| Strategy | Behavior | Trade-off |
|----------|----------|-----------|
| **Batch** | Rolls to latest commit (potentially large jumps) | Maximum throughput; harder to bisect failures |
| **N-Batch** | Maximum 20 commits per roll | Balance of throughput and bisectability |
| **Single** | One commit at a time | Maximum clarity; risks falling behind |

### Operational Modes

- **Running**: Continuous CLs uploaded, tested, and landed
- **Stopped**: No activity; in-progress CLs closed
- **Dry Run**: CLs uploaded and tested via CQ dry run but not landed

### Failure Handling

- When a roll fails CI, it is automatically closed and a new roll with the next revision is attempted
- "Parent project gardeners should revert first and ask questions later" and stop the roller
- Child project owners can strategically stop the roller when "the current roll is doomed to fail and the next will contain a fix"

## DEPS System

The DEPS file is the central registry: stores URLs, commit hashes, and metadata for `gclient` to manage all external dependencies.

### Key Properties

- All dependencies pinned to exact commit hashes
- External repos MUST be mirrored to `chromium.googlesource.com`
- Two key tools: `gclient setdep` (updates specific deps) and `roll-dep` (advances to latest main branch commit)
- `checkdeps` tool validates internal header inclusion rules

### Dependency Classification

| Type | Update Mechanism | Description |
|------|-----------------|-------------|
| **Autoroll** | Automated service | Continuous, no manual intervention |
| **Manual** | Owner-initiated via `roll_deps` | Regular but human-driven |
| **Static** | None (exception required) | Non-updated versions |
| **Static.HardFork** | None | "Diverged from upstream, no longer updatable" |

### Hard Fork Requirements

- Document "a revision/version/cpe which represents the closest point of divergence from the upstream"
- Must include bug tracker reference justifying the hard fork status
- "Changes are authored by Chromium Authors"
- Transitive rule: "If the parent is Static/Static.HardFork then children must be too"

### Code Hygiene Rule

"Do not reformat or apply Chromium-style formatting to any code within the dependency src directory" — preserves clean diffs against upstream.

## Applicability to Smaller Projects

The key lessons from Chromium's system:
1. **Classify each dependency** by its update posture (auto/manual/static/hard-fork)
2. **Pin to exact commits** — never float on branches
3. **Don't reformat vendor code** — keep diffs minimal
4. **Document divergence point** for hard forks
5. **Continuous testing of rolls** catches breakage early
6. **Revert-first policy** keeps trunk green
