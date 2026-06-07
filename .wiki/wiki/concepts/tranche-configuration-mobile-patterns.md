---
title: "Tranche Configuration Mobile Patterns"
type: concept
tags: [mobile, ui-patterns, tranche, touch, responsive, ehash-gui]
created: 2026-06-06
updated: 2026-06-06
confidence: high
sources:
  - 2026-06-06-multi-thumb-slider-patterns
  - 2026-06-06-baymard-form-benchmarks
  - 2026-06-06-cognitive-load-financial-config
  - 2026-06-06-stripe-pricing-table-patterns
summary: "Mobile-specific patterns for configuring difficulty tranches on touch devices. Covers card-based layouts, numeric steppers over sliders, bottom-sheet editing, progressive disclosure strategies for small screens, and touch-optimized validation timing."
---

# Tranche Configuration Mobile Patterns

> Mobile tranche configuration requires aggressive progressive disclosure, touch-optimized controls, and card-based layouts that present one tranche at a time rather than the table overview used on desktop.

## Layout: Card Stack

Desktop's table view collapses to a card stack on mobile:

```
┌─────────────────────────────┐
│  Tranche Configuration      │
│  4 tranches configured      │
├─────────────────────────────┤
│  ┌─────────────────────┐    │
│  │ ● Low               │    │
│  │ 0 – 2^20 │ 1.0x    │    │
│  │ 12,847 shares       │    │
│  │              [Edit ›]│    │
│  └─────────────────────┘    │
│                             │
│  ┌─────────────────────┐    │
│  │ ● Medium            │    │
│  │ 2^20 – 2^28 │ 1.5x │    │
│  │ 4,231 shares        │    │
│  │              [Edit ›]│    │
│  └─────────────────────┘    │
│                             │
│  ┌─────────────────────┐    │
│  │ ● High              │    │
│  │ 2^28 – 2^36 │ 2.0x │    │
│  │ 891 shares          │    │
│  │              [Edit ›]│    │
│  └─────────────────────┘    │
│                             │
│  [+ Add Tranche]           │
└─────────────────────────────┘
```

Each card shows: name, difficulty range, payout multiplier, active share count.

## Editing: Bottom Sheet

Tapping "Edit" opens a bottom sheet (not a new page — maintains context):

```
┌─────────────────────────────┐
│  (dimmed card list above)   │
│                             │
├─────────────────────────────┤
│  ═══  Edit: Medium          │
│                             │
│  Name                       │
│  ┌───────────────────────┐  │
│  │ Medium                │  │
│  └───────────────────────┘  │
│                             │
│  Difficulty Range           │
│  ┌────────────┐ ─ ┌──────┐ │
│  │ 1,048,576  │   │ 268M │ │
│  └────────────┘   └──────┘ │
│  Captures ~23% of hashrate  │
│                             │
│  Payout Multiplier          │
│  [─] [████ 1.5x ████] [+]  │
│                             │
│  ▸ Advanced Options         │
│                             │
│  [Cancel]    [Save Changes] │
└─────────────────────────────┘
```

**Why bottom sheet over navigation:**
- Context preserved (user sees card list is still there)
- Faster dismiss (swipe down)
- No back-button confusion (NNG: back buttons break multi-step configs)
- Partial reveal possible (peek at cards above)

## Input Controls: Mobile Adaptations

### Difficulty Values: Numeric Input + Stepper

Sliders are imprecise on touch (NNG research). Replace with:

```
Min Difficulty
┌───────────────────────────────┐
│  1,048,576                [×] │  ← direct text input
└───────────────────────────────┘
    [-1000]  [-100]  [+100]  [+1000]   ← coarse/fine steppers
```

- Direct text input for exact values
- Stepper buttons for increment/decrement at multiple scales
- Clear button (×) for starting over
- Numeric keyboard auto-triggered (inputmode="numeric")

### Payout Rate: Segmented Stepper

```
Payout Multiplier
[0.5x] [1.0x] [1.5x] [2.0x] [2.5x] [3.0x]
         ↑ selected (highlighted)
```

For discrete options, segmented control > slider on mobile:
- Larger tap targets per option
- No precision problems
- Clear selection state
- Accessible with VoiceOver/TalkBack

### Template Selection: Horizontal Scroll

```
Start from template:
┌──────────┐ ┌──────────┐ ┌──────────┐
│ Standard │ │ High-    │ │ Uniform  │ →
│ 4-tier   │ │ Diff     │ │ Dist     │
│          │ │ Focus    │ │          │
└──────────┘ └──────────┘ └──────────┘
```

## Progressive Disclosure on Mobile

More aggressive than desktop due to screen constraints:

**Always visible (card summary):**
- Tranche name
- Difficulty range (formatted)
- Payout rate

**First tap (edit sheet):**
- Editable name, difficulty bounds, payout rate
- Impact preview ("Captures ~X% of hashrate")
- "Advanced Options" disclosure

**Second tap (advanced disclosure):**
- Fee rate override
- Time-weighted multiplier
- Keyset rotation config

## Validation on Mobile

**Same timing rules as desktop (on blur), with mobile nuances:**
- Virtual keyboard dismiss = blur event → validate then
- Stepper button tap = value change → validate immediately (not "typing")
- Show validation below field, never above (keyboard pushes content up)
- Green checkmark: compact (no long success messages on small screens)
- Error: red outline + single-line message

## Wizard Mode on Mobile

Step indicator compresses to dots:

```
●──●──○──○
Step 2 of 4: Set Difficulty Ranges
```

One field group per screen on small phones. Swipe or button to advance.

## Gesture Patterns

- **Swipe down** on bottom sheet: dismiss (cancel)
- **Swipe left** on card: reveal quick actions (delete, duplicate)
- **Long press** on card: reorder mode (drag to reposition tranche priority)
- **Pinch** on slider (if used): zoom into range for precision

## Performance

- Target: <100ms for parameter update feedback
- Optimistic UI: show new values immediately, sync to backend async
- Skeleton loading for card list on initial load
- Offline support: queue changes, sync when connected

## See Also

- [[tranche-configuration-ui-patterns]] — full pattern library (desktop + mobile)
- [[egui-daemon-dashboard-architecture]] — the desktop framework context

## Sources

- [Multi-Thumb Slider Patterns](../../raw/articles/2026-06-06-multi-thumb-slider-patterns.md)
- [Form Benchmarks](../../raw/articles/2026-06-06-baymard-form-benchmarks.md)
- [Cognitive Load in Financial Config](../../raw/articles/2026-06-06-cognitive-load-financial-config.md)
- [Stripe Pricing Table](../../raw/articles/2026-06-06-stripe-pricing-table-patterns.md)
