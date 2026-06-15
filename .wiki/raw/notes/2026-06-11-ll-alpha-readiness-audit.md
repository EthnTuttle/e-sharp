---
title: "Lessons Learned: Alpha Readiness Audit"
type: lessons-learned
source: session
date: 2026-06-11
tags: [lessons-learned, alpha, operations, melt, gui]
lesson_count: 2
category: notes
confidence: high
summary: "LN-only melt is the default; GUI lacks operational visibility for alpha confidence"
---

# Lessons Learned: Alpha Readiness Audit

> Extracted from session on 2026-06-11. 2 lessons from Socratic dialogue on alpha readiness for connecting to Braiins.

## Lesson 1: Melt is LN-only by default

**Category**: discovery
**Context**: Assessing whether the mint could accidentally melt to on-chain or other non-LN methods during alpha.
**Symptom**: N/A — proactive audit question
**Root cause**: The mint's `get_settings()` explicitly returns `onchain: None`, `bolt12: None`. The only external melt path is BOLT11 via LDK. Without an invoice, the mint does an internal ecash swap (token-to-token). If LDK is disabled, external melts fail with "Lightning backend not available for melt payout."
**Fix**: No fix needed — the architecture already constrains this.
**Rule**: The ehash-mint melt surface is BOLT11-only for external payouts; no configuration is needed to restrict it. Internal swaps (no invoice provided) are the only other path.

## Lesson 2: Hashboard GUI has operational blind spots for alpha

**Category**: discovery
**Context**: Determining if the GUI enables the operator to monitor and manage the system without SSH.
**Symptom**: N/A — gap analysis
**Root cause**: The GUI was built for daemon management and wallet/melt operations, not operational monitoring. It shows service status (running/stopped, CPU, RAM) and enables melt execution, but does not surface: LN channel state, inbound/outbound liquidity, payment history, mint reserve balance, or silent failure alerts.
**Fix**: For alpha, the operator must supplement Hashboard with direct LN node inspection (CLI or separate tool) to verify liquidity and detect failed payments.
**Rule**: Process management (start/stop/resource) is necessary but not sufficient for operational confidence — liquidity visibility and payment-failure detection are the minimum additions for an alpha where real funds flow.
