---
title: "Playbook: Tranche Configuration UI Design"
type: playbook
created: 2026-06-06
sources: 11
articles: 3
question: "What are the best mobile and desktop UI patterns for creating financial tranche configurations and modeling?"
---

# Playbook: Tranche Configuration UI Design

> How to design the difficulty-tranche configuration interface for ehash-gui — covering both desktop (egui) and future mobile/web surfaces.

## Executive Summary

Tranche configuration needs **two interaction modes**: a wizard for initial setup and a table+panel for ongoing management. Key constraints: maximum 5-7 tranches visible (Miller's Law), 3-4 parameters per tranche visible (progressive disclosure), validate on blur not during typing, and always provide external memory (visible summary of other tranches while editing one). Sliders are useful for visual overview but must be paired with numeric inputs — 50%+ of users misinterpret dual-point sliders alone.

## Key Findings

### 1. Two-Mode Architecture

| Mode | When | Pattern | Users |
|------|------|---------|-------|
| Setup Wizard | First-time config, reset | Multi-step with progress indicator | Novice/infrequent |
| Management Table | Daily adjustment | Table + nonmodal side panel | Expert/frequent |

### 2. Critical Component Patterns

**Multi-Thumb Difficulty Slider:**
- Log scale (mining difficulty is exponential)
- Colored segments between thumbs per tranche
- ALWAYS pair with numeric text inputs (50%+ misinterpret sliders alone)
- 44px minimum touch targets
- Live feedback: "Captures ~X% of submitted shares"

**Inline Validation:**
- Validate on blur (never while typing)
- Clear errors immediately on correction (keystroke-level)
- Positive confirmation: ✓ + semantic message ("Valid: medium-difficulty tier")
- Cross-tranche validation: check overlaps/gaps

**Progressive Disclosure (2 levels max):**
- Level 1: difficulty range, payout multiplier, status
- Level 2: fee rate, time-weighted multiplier, keyset rotation

### 3. Cognitive Constraints

| Constraint | Limit | Design Response |
|-----------|-------|----------------|
| Working memory | 7±2 items | Max 5-7 tranches visible |
| Parameters per chunk | 3-4 | Essential fields only; rest behind disclosure |
| Decision time | Increases with options | Highlight recommended/template configs |
| Satisficing | Most users settle for "good enough" | Provide smart defaults + show impact |

### 4. Mobile Adaptation

- Card stack replaces table
- Bottom sheet replaces side panel
- Numeric steppers replace sliders (touch precision too low)
- Bottom-anchored primary actions for thumb reach
- More aggressive progressive disclosure

### 5. Quantitative Targets

| Metric | Target |
|--------|--------|
| Fields visible per tranche | 3-4 |
| First-try success rate | ≥78% (guideline-compliant benchmark) |
| Total wizard steps | 3-5 |
| Touch targets | 44px minimum |
| Update feedback latency | <100ms |
| Progress indicator benefit | 3× patience |

## Anti-Patterns

1. Linear scale for exponential difficulty values
2. Splitting "difficulty range" into two separate min/max fields
3. Modal dialogs that hide other tranches
4. Validating while user is still typing
5. 3+ levels of progressive disclosure
6. No state preservation (losing config on exit)
7. Placeholder-only labels (disappearing text)
8. Beauty masking dysfunction (test ugly prototypes too)

## Actionable Steps

### Phase 1: Desktop (egui) Implementation
1. Build table view with all tranches visible (name, difficulty range, payout, shares, status)
2. Add nonmodal side panel for editing (triggered by row click/button)
3. Implement multi-thumb slider as visual overview above table
4. Add inline validation with blur-triggered checking
5. Provide 2-3 preset templates ("Standard 4-tier", "High-difficulty focus", "Uniform")

### Phase 2: Setup Wizard
1. 4-step wizard: Choose Template → Set Boundaries → Configure Payouts → Review
2. Step indicator with descriptive labels
3. State preservation (exit/resume)
4. Smart defaults pre-filled from network conditions
5. Real-time preview showing distribution of hashrate across tranches

### Phase 3: Mobile Surface
1. Card-based tranche list (one card per tranche)
2. Bottom sheet for editing (maintains context)
3. Numeric steppers with multiple scales (±100, ±1000, ±10000)
4. Segmented controls for discrete options (payout multiplier tiers)
5. Horizontal-scroll template selector

## Examples from Production

| Product | Pattern Used | Lesson |
|---------|-------------|--------|
| Stripe Pricing Table | Horizontal tier cards + "Recommended" badge | Visual hierarchy for tier comparison |
| AWS S3 Storage Classes | Comprehensive comparison table with tradeoffs | Table format for detailed tier comparison |
| Tax brackets (IRS) | Progressive table + clear range formatting | How to present bracket boundaries |
| Audio equalizers | Multiple vertical sliders (frequency bands) | Visual metaphor for multi-band adjustment |
| noUiSlider | Colored connects between handles | Range visualization with tier colors |

## Sources

- Nielsen Norman Group: Progressive Disclosure, Complex App Design, Wizards, Data Tables
- Baymard Institute: Inline Validation, Form Benchmarks
- W3C ARIA: Multi-Thumb Slider Pattern
- Smashing Magazine: Hidden vs Disabled States (2024)
- Stripe: Pricing Table Documentation
- Industry: VisiCalc→Excel→Bloomberg historical evolution

## Remaining Gaps

1. **egui-specific slider implementation** — no multi-thumb slider widget exists in egui; need custom widget or egui_extras
2. **Real user testing data** — no published studies specifically on mining tranche configuration UX
3. **Accessibility in egui** — egui's accessibility support is evolving; screen reader integration for sliders uncertain
4. **Collaborative configuration** — multi-user tranche editing patterns (if pool has multiple operators)
5. **Mobile framework choice** — egui mobile vs native vs web (depends on ADR decision)
