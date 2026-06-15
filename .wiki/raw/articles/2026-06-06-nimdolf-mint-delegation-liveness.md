---
title: "Nimdolf: Non-interactive Mint Delegation on Liveness Failure"
source: https://gist.github.com/lukechilds/302e7fa04b09d6e4568bdcd64cb43356
type: article
author: Luke Childs
tags: [ecash, mint-liveness, delegation, taproot, timelock, fault-tolerance, non-custodial]
summary: "Companion protocol to Spillman ecash addressing mint liveness failure through timelocked delegation to backup mints, creating 1-of-n liveness through circular delegation."
ingested: 2026-06-06
confidence: high
---

# Nimdolf: Non-interactive Mint Delegation on Liveness Failure

## Overview

Addresses the critical failure mode of ecash mints: what happens when the mint goes offline? Reserves are held in Taproot outputs with timelocked script paths allowing delegate mints to claim after 7+ days.

## Key Design

- **Circular delegation**: Creates 1-of-n liveness — if any single mint in a network stays live, all users across the network can eventually redeem
- **Taproot timelock paths**: Reserves sit in outputs where delegate mints can spend via script path after a defined delay
- **Spent-proof database**: Delegates need the original mint's spent-proof DB, maintained via continuous monitoring of a published feed
- **BLS-based verification**: Requires ecash supporting public proof verification without revealing blinding factors; BLS-based schemes preferred over DLEQ

## Relationship to Spillman Channels

This protocol is the liveness complement to the Spillman channel proposal:
- **Spillman channels** solve: "What if the mint steals?" (answer: they can't, funds are self-custodial)
- **Nimdolf** solves: "What if the mint disappears?" (answer: delegate mints can take over after timeout)

Together they form a complete system where users have both:
1. Unilateral exit from credit contracts (Spillman)
2. Continued service from delegate mints (Nimdolf)

## See Also

- [[spillman-ecash-non-custodial-protocol]] — the custody solution this complements
- [[ecash-mint-dos-threat-model]] — broader mint failure modes
