---
title: "Android Common Kernels: Fork Management and Lifecycle Phases"
source: https://source.android.com/docs/core/architecture/kernel/android-common
type: article
tags: [fork-management, android, kernel, lifecycle, upstream-first]
created: 2026-06-17
summary: "Android's ACK fork model uses trunk-based development with three lifecycle phases (Development, Stabilization, KMI Frozen) and an upstream-first philosophy that replaced periodic rebasing."
confidence: high
---

# Android Common Kernels: Fork Management and Lifecycle Phases

## Branching Architecture

### Primary Development Branch

`android-mainline` serves as the trunk for feature development. It receives regular merges from upstream whenever Linus Torvalds publishes new releases or release candidates.

**Critical evolution**: Prior to 2019, ACKs were constructed by cloning recent LTS kernels and applying Android-specific patches. This was abandoned because "the significant effort to forward port and test Android patches" was unsustainable — replaced by continuous integration via `android-mainline`.

### GKI Kernel Branches

Naming convention: `ANDROID_RELEASE-KERNEL_VERSION`
- `android14-6.1` (Android 14 with Linux 6.1)
- `android15-6.6` (Android 15 with Linux 6.6)

When upstream declares a new LTS kernel, the corresponding ACK branch is forked from `android-mainline`.

## Fork Maintenance Model

### LTS Merge Strategy

"Other common kernel branches receive regular merges from their associated LTS kernel." Merges occur immediately after upstream LTS releases.

### Branch Lifecycle Phases

| Phase | Behavior | Duration |
|-------|----------|----------|
| **Development** | Features accepted freely | Until Android release stabilizes |
| **Stabilization** | KMI tracking activates; breaking changes accepted on 2-week cadence | Pre-release period |
| **KMI Frozen** | "No KMI-breaking changes unless serious security issue" | Post-release (years) |

### Vendor Patch Management

The frozen phase permits:
- Bug fixes
- Partner features that preserve KMI stability
- New exported functions

Prohibited:
- Adding fields to structures used by KMI interfaces
- Any change that would break existing module binary compatibility

## Upstream-First Philosophy

"Generally, feature development should be done on mainline Linux and not on Android common kernels. Upstream development is strongly encouraged, and after development is accepted there, it can be backported to the specific ACK branch as needed."

## Key Lessons for Smaller Forks

1. **Continuous merge beats periodic rebase**: The pre-2019 "clone + patch" model failed at scale; incremental integration works better
2. **Lifecycle phases clarify expectations**: A fork in "development" phase has different rules than one in "frozen" phase
3. **Upstream-first saves long-term effort**: Patches accepted upstream never need rebasing again
4. **Explicit naming shows relationship**: Branch names encode both the fork's identity AND the upstream base
5. **LTS-targeting provides stability**: Fork from stable tags, not HEAD
