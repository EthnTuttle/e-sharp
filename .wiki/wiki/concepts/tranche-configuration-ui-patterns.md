---
title: "Tranche Configuration UI Patterns"
type: concept
tags: [ui-patterns, tranche, configuration, egui, financial-ui, ux, ehash-gui]
created: 2026-06-06
updated: 2026-06-06
confidence: high
sources:
  - 2026-06-06-nngroup-progressive-disclosure
  - 2026-06-06-nngroup-complex-application-design
  - 2026-06-06-nngroup-wizard-design-pattern
  - 2026-06-06-nngroup-data-tables-design
  - 2026-06-06-baymard-inline-validation
  - 2026-06-06-baymard-form-benchmarks
  - 2026-06-06-multi-thumb-slider-patterns
  - 2026-06-06-cognitive-load-financial-config
  - 2026-06-06-stripe-pricing-table-patterns
  - 2026-06-06-hidden-disabled-states-config-ux
summary: "Comprehensive UI/UX patterns for configuring difficulty-tranche keysets in ehash-gui. Covers two interaction modes (initial setup wizard vs ongoing management table), component patterns (multi-thumb sliders, inline validation, progressive disclosure), cognitive constraints (7±2 tranches, 3-4 params visible), and mobile adaptation strategies."
---

# Tranche Configuration UI Patterns

> Two interaction modes serve different user states: a **wizard** for initial tranche setup (infrequent, complex, novice-friendly) and a **table+panel** for ongoing management (frequent, expert-oriented). Both share component-level patterns for input, validation, and feedback.

## Two-Mode Architecture

### Mode 1: Initial Setup Wizard

For first-time configuration or when creating a new tranche set from scratch.

```
┌─────────────────────────────────────────────┐
│  [1]─────[2]─────[3]─────[4]               │
│  Tranches  Ranges  Payouts  Review          │
│                                             │
│  Step 2: Set Difficulty Ranges              │
│  ┌───────────────────────────────────────┐  │
│  │  ●────────●────────●────────●         │  │
│  │  │  Low   │  Med   │  High │  Ultra   │  │
│  │  0      2^20    2^28     2^36   2^48  │  │
│  └───────────────────────────────────────┘  │
│                                             │
│  Tranche 1: Low          [0 - 1,048,576]   │
│  Tranche 2: Medium   [1,048,576 - 268M]    │
│  Tranche 3: High         [268M - 68.7B]    │
│  Tranche 4: Ultra       [68.7B - 281T]     │
│                                             │
│  ← Previous         [Save & Continue →]    │
└─────────────────────────────────────────────┘
```

**When to use:** Infrequent setup, novice users, complex multi-parameter configuration.

**Design requirements** (from NNG wizard research):
- Clear step indicator with current-step highlighting
- State preservation (exit + resume without data loss)
- Self-sufficient steps (no referencing other steps)
- Smart defaults from templates for returning users
- Descriptive navigation ("Set Difficulty Ranges →" not "Next →")

### Mode 2: Ongoing Management Table

For adjusting existing tranches — expert-oriented, direct manipulation.

```
┌──────────────────────────────────────────────────────────────┐
│  Tranche Configuration                    [+ Add Tranche]    │
├──────────┬─────────────┬──────────┬─────────┬───────────────┤
│  Name    │ Difficulty  │ Payout   │ Shares  │ Actions       │
├──────────┼─────────────┼──────────┼─────────┼───────────────┤
│  Low     │ 0 – 2^20   │ 1.0x     │ 12,847  │ [Edit] [···]  │
│  Medium  │ 2^20 – 2^28│ 1.5x     │ 4,231   │ [Edit] [···]  │
│  High    │ 2^28 – 2^36│ 2.0x     │ 891     │ [Edit] [···]  │
│  Ultra   │ 2^36+       │ 3.0x     │ 47      │ [Edit] [···]  │
└──────────┴─────────────┴──────────┴─────────┴───────────────┘
```

Clicking "Edit" opens a **nonmodal side panel** (preferred over modals — preserves table visibility for reference):

```
┌─────────────────────────┬────────────────────────┐
│  [Table stays visible]  │  Edit: Medium Tranche  │
│                         │                        │
│                         │  Name: [Medium      ]  │
│                         │  Min:  [1,048,576   ] ✓│
│                         │  Max:  [268,435,456 ] ✓│
│                         │  Rate: [1.5x        ] ✓│
│                         │                        │
│                         │  ▸ Advanced Options     │
│                         │                        │
│                         │  Impact: ~23% of       │
│                         │  network hashrate      │
│                         │                        │
│                         │  [Cancel]  [Save]      │
└─────────────────────────┴────────────────────────┘
```

## Component Patterns

### Multi-Thumb Difficulty Slider

Visual overview of all tranche boundaries on a single axis.

**Implementation:**
- Colored segments between thumbs (one color per tranche)
- Non-linear scale (log2 for mining difficulty) — 83% of implementations incorrectly use linear
- Text input fields paired with each thumb for precise entry
- Live feedback: "Captures ~X% of submitted shares"
- Minimum distance enforcement between thumbs

**Constraints:**
- 50%+ users misinterpret dual-point sliders → pair with explicit numeric fields
- Touch targets: 44px minimum per W3C
- On mobile: consider replacing slider with numeric steppers

### Inline Validation

Validate tranche parameters with correct timing.

| Timing | Pattern | Example |
|--------|---------|---------|
| On blur | Range check | "Difficulty must be between 0 and 2^48" |
| On blur | Cross-tranche | "Overlaps with High tranche" |
| Real-time (informational) | Impact preview | "Captures ~15% of network hashrate" |
| On change (after first error) | Error clearing | Remove error immediately when input becomes valid |
| On completion | Positive confirmation | ✓ "Valid: medium-difficulty tier" |

**Key rule:** Never validate while user is still typing. Trigger on blur (when they leave the field).

### Progressive Disclosure

Two levels maximum before usability degrades.

**Level 1 (always visible per tranche):**
- Difficulty range (min–max)
- Payout multiplier
- Status indicator (active/calculating/expired)

**Level 2 (behind "Advanced Options" disclosure):**
- Custom fee rate override
- Time-weighted multiplier settings
- Keyset rotation schedule
- Proof-of-work algorithm constraints

**Never at Level 3** — if you need it, the design needs simplification.

### Disabled vs Hidden States

| State | Example | UI Treatment |
|-------|---------|-------------|
| Disabled + explained | Payout rate during calculation | Grayed + "Calculating based on network difficulty..." |
| Disabled + actionable | Delete with active shares | Grayed + "Cannot delete: 47 active shares" |
| Hidden (irrelevant) | Debug fields in production | Not rendered |
| Hidden (mode-dependent) | Advanced proof options in Simple mode | Behind mode toggle |

## Cognitive Constraints

### Capacity Limits

- **Maximum tranches displayed:** 5-7 simultaneously (Miller's Law: 7±2)
- **Parameters visible per tranche:** 3-4 essential (name, difficulty range, payout, status)
- **Decision time:** Increases with options (Hick's Law) → highlight recommended/default configurations
- **Working memory:** Users cannot hold all tranche parameters simultaneously → provide external memory (always-visible summary)

### Satisficing Behavior

Most users will settle for "good enough" configuration. Design response:
1. **Provide templates:** "Standard 4-tier" / "High-difficulty focus" / "Uniform distribution"
2. **Smart defaults:** Pre-fill based on network conditions
3. **Show impact without requiring optimization:** "Your current config captures 94% of submitted work"
4. **Make defaults easy to accept, hard to break:** Validation prevents invalid states

### External Memory

When editing one tranche, all other tranches must remain visible (or quickly accessible):
- Table mode: table stays visible alongside edit panel
- Wizard mode: summary sidebar showing configured tranches
- Mobile: collapsible summary at top showing other tranches

## Mobile Adaptation

### Layout Changes

| Desktop | Mobile |
|---------|--------|
| Table + side panel | Stacked cards + full-screen edit |
| Multi-thumb slider | Numeric steppers or single-tranche slider |
| Horizontal step indicator | Compact dot indicator |
| Side-by-side comparison | Swipeable cards |

### Touch Considerations

- Thumb hit targets: 44×44px minimum
- Slider precision poor on touch → add stepper buttons and direct text input
- Accordion for tranche list (expand one at a time)
- Responsive step indicator switches to vertical below 532px (Ant Design pattern)

### Mobile-First Principles

- Fast loading: every 100ms delay = 1% conversion loss
- Fewer fields visible at once (progressive disclosure more aggressive)
- Bottom-anchored primary actions (Save/Continue) for thumb reach
- Optimistic UI updates (don't block on server validation)

## Quantitative Benchmarks

| Metric | Target | Source |
|--------|--------|--------|
| Fields per tranche (visible) | 3-4 max | Baymard (17% abandon at complexity) |
| Total form fields | ≤8 essential | Baymard (11.3 average, 8 necessary) |
| First-try success rate | ≥78% | NNG CHI study (guideline-compliant) |
| Validation timing | On blur | Baymard (premature → frustration) |
| Step count (wizard) | 3-5 | UXmatters (3-7 optimal range) |
| Mobile thumb targets | 44px min | W3C ARIA |
| Progress indicator benefit | 3× patience | U. Nebraska-Lincoln |

## Anti-Patterns to Avoid

1. **Split single concepts into multiple fields** — "Difficulty range 100-200" is ONE input, not two
2. **Placeholder-only labels** — disappearing text strains memory in financial inputs
3. **Reset/Clear buttons** — high accidental deletion risk ($12M/year cost from one bad field at Expedia)
4. **3+ disclosure levels** — users get lost navigating between levels
5. **Linear scale for difficulty** — mining difficulty is exponential; use log scale
6. **Validate while typing** — premature validation causes frustration and slowdown
7. **Modal dialogs for editing** — obscures reference data (other tranches) users need visible
8. **Dropdowns for 2-3 options** — radio buttons/segmented controls are faster
9. **No state preservation** — configuration must survive exit + resume
10. **Beauty over function** — aesthetic-usability effect masks real problems during testing

## See Also

- [[egui-daemon-dashboard-architecture]] — the GUI framework these patterns implement within
- [[share-tokenization-landscape]] — the domain context (difficulty-tranche keysets)
- [[tranche-configuration-mobile-patterns]] — mobile-specific deep dive
- [[financial-modeling-interface-evolution]] — historical context informing design choices

## Sources

- [Progressive Disclosure](../../raw/articles/2026-06-06-nngroup-progressive-disclosure.md)
- [Complex Application Design Guidelines](../../raw/articles/2026-06-06-nngroup-complex-application-design.md)
- [Wizard Design Pattern](../../raw/articles/2026-06-06-nngroup-wizard-design-pattern.md)
- [Data Table Design](../../raw/articles/2026-06-06-nngroup-data-tables-design.md)
- [Inline Validation](../../raw/articles/2026-06-06-baymard-inline-validation.md)
- [Form Benchmarks](../../raw/articles/2026-06-06-baymard-form-benchmarks.md)
- [Multi-Thumb Slider Patterns](../../raw/articles/2026-06-06-multi-thumb-slider-patterns.md)
- [Cognitive Load in Financial Config](../../raw/articles/2026-06-06-cognitive-load-financial-config.md)
- [Stripe Pricing Table](../../raw/articles/2026-06-06-stripe-pricing-table-patterns.md)
- [Hidden vs Disabled States](../../raw/articles/2026-06-06-hidden-disabled-states-config-ux.md)
