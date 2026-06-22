---
title: "Lessons Learned: Cargo Patch Resolution & Fork Rebase Lockstep"
type: lessons-learned
source: session
date: 2026-06-20
tags: [lessons-learned, cargo, patches, stratum-fork, sv2-apps, rebase, share-validation]
lesson_count: 5
category: notes
confidence: high
summary: "Resolved channels_sv2/stratum-core patch resolution failure by discovering fork was on wrong upstream tag; rebased stratum to v1.10.0 for API lockstep with sv2-apps v0.5.0"
---

# Lessons Learned: Cargo Patch Resolution & Fork Rebase Lockstep

> Extracted from session on 2026-06-20. 5 lessons covering Cargo workspace patch mechanics, fork version lockstep between stratum and sv2-apps, and the deploy pipeline for ehash-jdc/translator.

## Lesson 1: Cargo [patch] sections only match by source URL

**Category**: gotcha
**Context**: channels_sv2 and stratum-core appeared in `[[patch.unused]]` in the lockfile despite being declared in the workspace Cargo.toml.
**Symptom**: `[[patch.unused]]` entries for channels_sv2, handlers_sv2, stratum-core in the lockfile. Local fork code not used.
**Root cause**: The patches were declared under `[patch."https://github.com/stratum-mining/stratum"]` but no crate in the dependency graph uses a `git = "..."` dependency from that URL. `stratum-apps` depends on `stratum-core = "0.4.0"` from **crates.io** (a version-only dep), so only `[patch.crates-io]` can intercept it.
**Fix**: Moved all patch entries to `[patch.crates-io]` and deleted the dead git-URL patch section entirely.
**Rule**: Cargo patches are keyed by source URL, not by crate name. A `[patch."<url>"]` section only affects dependencies that reference that exact URL. If the dep comes from crates.io (version-only), it MUST be patched under `[patch.crates-io]` regardless of where the fork repo lives.

## Lesson 2: sv2-apps v0.5.0 pins stratum at v1.10.0, not v1.9.0

**Category**: discovery
**Context**: After fixing the patch section, compilation failed with missing API (OpenChannelInvalidNominalHashrate, set_stable_hashrate, error_code constants). The stratum fork was based on v1.9.0.
**Symptom**: `error[E0599]: no variant or associated item named 'OpenChannelInvalidNominalHashrate'` and many similar missing-method errors.
**Root cause**: sv2-apps v0.5.0 contains commits like `chore(deps): update stratum-core to f465e0a` where `f465e0a` IS the v1.10.0 tag. The crates.io publish of `channels_sv2 6.0.0` happened AFTER the v1.9.0 git tag and includes 7 additional commits (error_code constants, stable_hashrate flag, accessor renames). Our fork branched at v1.9.0, missing those.
**Fix**: Rebased stratum `ehash-dev` from v1.9.0 onto v1.10.0. The 5 ehash commits replayed cleanly (1 minor merge conflict in imports).
**Rule**: When maintaining forked submodule pairs (stratum + sv2-apps), determine the lockstep point by checking what stratum-core commit sv2-apps actually pins to (look at `chore(deps): update stratum-core to <sha>` commits), not by matching release tag numbers. v0.5.0 ≠ v1.9.0 in this case.

## Lesson 3: Cherry-pick creates rebase debt; prefer rebasing onto a new base

**Category**: rule
**Context**: Initial instinct was to cherry-pick the 2 missing upstream commits (stable_hashrate + error_code constants). User asked "why not rebase? will this plan enable easy future rebases?"
**Symptom**: N/A (prevented)
**Root cause**: Cherry-picking duplicates commits. When the fork is later rebased onto a newer upstream tag, those duplicated commits create conflicts with their upstream originals.
**Fix**: Used `git rebase --onto v1.10.0 v1.9.0 ehash-dev` to replay ehash commits on the new base instead of cherry-picking.
**Rule**: For rebased patch-set forks, always move the base forward (`rebase --onto <new-base> <old-base> <branch>`) rather than cherry-picking individual upstream commits. This keeps the commit graph clean and future rebases trivial.

## Lesson 4: systemd service ExecStart path determines which binary runs

**Category**: gotcha
**Context**: After building the new translator binary in `forks/sv2-apps/miner-apps/target/release/`, the translator still crashed with old behavior (SocketClosed immediately after channel open).
**Symptom**: Translator connected to JDC, opened channel, then immediately disconnected in a tight retry loop (~2s).
**Root cause**: The `ehash-translator.service` unit had `ExecStart=` pointing to `/home/ethan/code/e-sharp/target/release/ehash-translator` (June 6 build), not to `forks/sv2-apps/miner-apps/target/release/ehash-translator` (today's build). The old binary didn't have the v1.10.0 API compatibility.
**Fix**: `systemctl --user stop ehash-translator && cp <new-binary> <service-path> && systemctl --user start ehash-translator`.
**Rule**: After building a new binary in a submodule workspace, check which path the systemd unit references (`ExecStart=`) and either copy the binary there or update the unit. The `ehash-jdc.service` points directly to the build output; `ehash-translator` requires manual copy to `target/release/` in the main workspace.

## Lesson 5: Translator filters shares by upstream SV2 target before forwarding to JDC

**Category**: pattern
**Context**: After full pipeline was running, the JDC showed no share activity for several minutes despite the miner CGI showing 297 accepted shares.
**Symptom**: Miner submitting shares, translator receiving `mining.submit`, but JDC seeing zero `SubmitSharesExtended` messages.
**Root cause**: The translator has its own SV1 vardiff (difficulty 3,880) for the miner, but only forwards shares upstream to JDC if they meet the SV2 target set by the JDC (~130,000 difficulty after vardiff ramp). Most miner shares pass the local SV1 check but don't reach the JDC target. At 86 TH/s with upstream diff 130k, expect ~1 share/90sec reaching JDC.
**Fix**: No fix needed — this is correct behavior. Wait for vardiff to stabilize and shares naturally reach the upstream target. Confirmed working after ~5 minutes: `valid share ... ☑️` and `ehash.report.sent` in JDC logs.
**Rule**: When debugging "no shares at JDC" while the miner shows shares accepted, check the SV2 `SetTarget` the JDC sends to the translator. Shares below that target are accepted by the translator locally but never forwarded upstream. The translator acts as a difficulty filter, not a passthrough.
