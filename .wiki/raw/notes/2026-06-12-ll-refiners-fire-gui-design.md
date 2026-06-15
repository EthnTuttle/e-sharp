---
title: "Lessons Learned: Refiner's Fire GUI Design Decisions"
type: lessons-learned
source: session
date: 2026-06-12
tags: [lessons-learned, gui, egui, architecture, alpha, mobile]
lesson_count: 4
category: notes
confidence: high
summary: "Alpha = real funds + polished UX; Refiner's Fire is a loosely coupled egui library crate; stay glow for desktop, defer wgpu to Android; abandon Compose for shared Rust UI"
---

# Lessons Learned: Refiner's Fire GUI Design Decisions

> Extracted from session on 2026-06-12. 4 lessons from design dialogue about the alpha GUI.

## Lesson 1: Melt is user-initiated, not auto-triggered by inbound payments

**Category**: correction
**Context**: Discussing the UX flow for when Braiins pays the LNURL and what triggers melt.
**Symptom**: I assumed sats arriving → automatic melt. User corrected twice.
**Root cause**: Conflation of two events: (1) LNURL payment arrives → keyset rotates to Melting state (makes ehash *redeemable*), vs (2) user explicitly pastes a LN invoice to spend ehash (the actual melt).
**Fix**: N/A — design clarification.
**Rule**: In ehash, inbound LN payments trigger keyset rotation (ehash becomes spendable), but melt is always user-initiated: the user decides when and where to spend by providing a LN invoice.

## Lesson 2: Alpha means real funds AND screenshottable UX — not one then the other

**Category**: correction
**Context**: I tried to separate "safe alpha" (minimal, functional) from "pretty product" (animations, trophies, lore) as sequential milestones.
**Symptom**: User rejected the separation — "I want to trust it with real funds in alpha AND have the nice UX."
**Root cause**: Assumption that alpha = MVP = ugly-but-functional. For this user, something worth sharing IS the validation criterion.
**Fix**: Design alpha to be visually polished from day one.
**Rule**: When the user defines alpha as "something I'd screenshot to share," visual polish is a shipping requirement, not a follow-up milestone. Don't separate safety from beauty as sequential phases unless explicitly told to.

## Lesson 3: Refiner's Fire as a loosely coupled library crate hosted by Hashboard

**Category**: pattern
**Context**: Deciding how to add the Forge/workbench view without tangling it with daemon management code.
**Symptom**: N/A — architectural decision.
**Root cause**: The same wallet UI will eventually live in a standalone mobile app. Coupling it to Hashboard's daemon ops would prevent reuse.
**Fix**: Refiner's Fire is a library crate that takes wallet state via a trait/struct, renders into any `egui::Ui`, and emits events (melt requests). Hashboard is just one host.
**Rule**: When a UI component will eventually be embedded in multiple hosts (desktop operator tool, standalone mobile app), extract it as a library crate from the start with a data-in/events-out interface boundary.

## Lesson 4: Stay on glow for desktop alpha, defer wgpu to Android milestone

**Category**: rule
**Context**: Deciding whether to switch rendering backend now for future Android compatibility.
**Symptom**: N/A — scope decision.
**Root cause**: wgpu is needed for Android (winit + NativeActivity), but glow is sufficient for desktop and avoids a backend migration in the critical path.
**Fix**: Alpha ships desktop-only on glow/eframe 0.31. wgpu switch happens when Android target begins.
**Rule**: Don't pay for a backend migration to support a platform you're not shipping yet. Defer cross-platform rendering changes to the milestone where the new platform actually ships.
