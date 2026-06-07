---
title: "Hidden vs Disabled States in Configuration UX"
source: https://www.smashingmagazine.com/2024/05/hidden-vs-disabled-ux/
type: article
tags: [ux, disabled-states, hidden-states, configuration, financial-ui, accessibility]
ingested: 2026-06-06
quality: 4
confidence: high
summary: "Smashing Magazine (2024) guidance on when to disable vs hide configuration options. Core rule: disable when users should know feature exists but can't access it; hide when irrelevant. Always explain WHY disabled. Applicable to tranche parameters that become unavailable based on system state."
---

# Hidden vs Disabled States in Configuration UX (Smashing Magazine, 2024)

## Core Decision Rule

- **Disable**: When users should know a feature exists but cannot currently access it
- **Hide**: When content is irrelevant and unusable in the current context

## When to Disable Tranche Options

- Temporary restrictions (e.g., "Difficulty calculation in progress")
- Incompatible filters applied
- Relevant but non-editable values (system-computed fields)
- Actions not yet available (prerequisite not met)

## Critical UX Principles

1. **Always explain WHY**: Never disable without justification — show reason + how to re-enable
2. **Avoid layout shifts**: When toggling visibility, maintain stable layout
3. **Never auto-remove**: Don't automatically remove unavailable options; disable and let users choose "hide all unavailable"
4. **Protective disclosure**: Disabled state serves as documentation of what's possible

## Application to Tranche Configuration

Tranche parameters that should be **disabled** (not hidden):
- Payout rate when difficulty calculation pending → "Calculating based on network difficulty..."
- Delete button when tranche has active shares → "Cannot delete: 47 active shares in this tranche"
- Resize when dependent tranches would become invalid → "Adjust adjacent tranche first"

Parameters that should be **hidden**:
- Advanced proof-of-work options when in "Simple" mode
- Debug/diagnostic fields in production UI
- Deprecated keyset parameters that are no longer relevant
