---
title: "Lessons Learned: Mobile Wallet UX User Stories"
type: lessons-learned
source: session
date: 2026-07-08
tags: [lessons-learned, mobile-ux, wallet, onboarding, tranche, fleet, mint]
lesson_count: 6
category: notes
confidence: high
summary: "User story interview revealed key UX decisions: mint-first framing, block-based decay visualization, app-as-monitor-not-router, and the ehash state machine (active→calculating→sats→expired)"
---

# Lessons Learned: Mobile Wallet UX User Stories

> Extracted from session on 2026-07-08. 6 lessons from a user story interview defining the MVP mobile wallet experience for small-scale miners.

## Lesson 1: Mint-First Framing Over Daemon Pairing

**Category**: correction
**Context**: The codebase frames the onboarding QR scan as "pairing with a daemon" (the JDC). The user story interview revealed the mental model should be "connecting to a mint."
**Symptom**: Current code uses `DaemonInfo`, `DaemonStore`, `PairingScreen` as primary abstractions. The QR format is `ehash://connect?ticket=<daemon>&pair=<token>&mint=<mint_node_id>`.
**Root cause**: The code was built infrastructure-out (JDC is the first thing contacted), but users don't know or care about the JDC. They care about the mint that holds their ecash.
**Fix**: Reframe UI language and screen names around the mint. "Connect to Mint" not "Pair with Daemon." The JDC pairing happens silently as implementation detail.
**Rule**: Name UX flows after what the user gains (wallet connected to mint), not what the system does (authenticated handshake with daemon process).

## Lesson 2: The App Is a Monitor, Not a Router

**Category**: discovery
**Context**: Clarifying what the app does when a miner is "added" — initial assumption was the app routes hashrate.
**Symptom**: Could easily over-design the app as a proxy/router in the mining data path.
**Root cause**: The actual mining data path is Miner → JDC/Translator → Pool. The app is never in that path. It has two separate concerns: wallet (talks to mint via Iroh) and fleet monitor (talks to miners on LAN via HTTP).
**Fix**: Keep these concerns architecturally separate. The app monitors and optionally configures miners, but never proxies or routes mining traffic.
**Rule**: When a system has a control plane (monitoring/config) and a data plane (hashrate flow), don't conflate them in the UX — users who don't understand the data plane can still use the control plane.

## Lesson 3: Ehash Tranche State Machine Is Four States Driven by Keyset Rotation

**Category**: discovery
**Context**: Defining what the wallet view shows and how ecash lifecycle works from the user's perspective.
**Symptom**: N/A — greenfield UX design.
**Root cause**: The mint's keyset rotations are the clock that drives tranche state transitions. Each keyset bucket moves through: active ehash (accumulating) → calculating (intermediate, rotation just happened) → sats-denominated (meltable, redeemable to LN) → expired (forfeited to mint).
**Fix**: The wallet carousel must clearly differentiate these four states with distinct visual treatments. Block countdown (not wall clock) shows time remaining. Visual decay animation as expiry approaches.
**Rule**: When a system state machine is driven by an external clock (block height / keyset rotation), surface the clock mechanism (block countdown) not a derived approximation (wall time) — users need to understand the actual trigger.

## Lesson 4: Observable Outcome Over Config Inspection for Error Detection

**Category**: pattern
**Context**: Detecting when a miner is added but not actually earning ecash (misconfigured stratum endpoint).
**Symptom**: User adds miner, miner appears healthy in fleet view, but no ecash accumulates.
**Root cause**: The miner might be pointed at a non-ehash endpoint. Rather than inspecting miner config to detect this, watch for the observable outcome: no ehash after 5 minutes.
**Fix**: Implement a 5-minute "no accumulation" warning after a miner is added. Don't try to parse/validate the miner's stratum URL.
**Rule**: Detect problems by their user-visible effect (no earnings flowing), not by inspecting internal configuration state — it's more reliable and communicates in terms the user understands.

## Lesson 5: Progressive Disclosure With Persistent Nudges Over Linear Wizards

**Category**: pattern
**Context**: Designing the post-onboarding experience — backup, miner setup, Translator suggestion.
**Symptom**: N/A — design decision.
**Root cause**: Target users (meetup/home miners) vary wildly in technical readiness. A linear wizard forces all users through the same path at the same pace.
**Fix**: Use persistent non-blocking indicators: backup needed badge (always visible until done, separate key vs config), "add miners" prompt, Translator suggestion when fleet grows. User acts when ready.
**Rule**: For heterogeneous-skill user bases, replace linear wizards with always-visible nudges — let the user's readiness determine the sequence, not the app's opinion about ordering.

## Lesson 6: Destructive Actions Need Honest Boundaries, Not Partial Migration

**Category**: correction
**Context**: Discussing what happens when a user changes mints or needs to start over.
**Symptom**: Temptation to build partial migration (keep labels, transfer config).
**Root cause**: Mint change is a fundamental identity reset (wallet-as-identity model, nostr-compatible keys). Partial migration creates ambiguous states and complex edge cases.
**Fix**: Mint change = full wipe. Multiple confirmation modals. No partial state preservation. Honest "start over" semantics.
**Rule**: When an operation is genuinely destructive to the user's identity/state, own that honestly in the UX — don't paper over it with partial migration that creates false continuity and hides the real consequence.
