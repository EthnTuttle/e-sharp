---
title: "Playbook: egui Custom Widget Development for Interactive Sliders and Range Controls"
type: playbook
tags: [playbook, egui, slider, custom-widget, range-control, tranche, ehash-gui]
created: 2026-06-06
updated: 2026-06-06
---

# Playbook: egui Custom Widget Development for Interactive Sliders and Range Controls

## Research Question

How to implement custom interactive slider and range controls in egui for the ehash-gui tranche configuration interface -- specifically multi-thumb difficulty-boundary sliders with non-linear mapping, precise value entry, and accessibility support.

## Key Findings

### 1. Widget Implementation Pattern (Canonical)

The egui Widget trait follows a strict 5-step pipeline: allocate space via `ui.allocate_response(desired_size, Sense::drag())`, check interaction via `response.interact_pointer_pos()`, map screen coordinates to domain values, update state + call `mark_changed()`, then render via the Painter API.

### 2. Drag Interaction is a Three-State Lifecycle

`drag_started()` / `dragged()` / `drag_stopped()` form the complete state machine. `drag_delta()` gives per-frame movement; `interact_pointer_pos()` gives absolute position for coordinate-to-value mapping. The DragValue widget demonstrates dual-mode (drag vs text-edit) using focus state, not separate widget instances.

### 3. Non-Linear Mapping is Mandatory for Difficulty Values

Weber-Fechner law proves that human perception is logarithmic. For mining difficulty spanning 2^10 to 2^40, logarithmic mapping ensures each equal physical slider movement produces an equal proportional change. Linear mapping would cluster 99.9% of useful range into the rightmost pixel.

### 4. Motor Performance Constrains Thumb Sizing

Fitts' Law (drag bandwidth: 4.0 bits/s) and the steering law (T = a + b*A/W) quantitatively predict that: thumb width directly determines acquisition time; track width determines maximum drag speed; crossover at 2.72cm favors drag over click-to-position for fine adjustments.

### 5. Multi-Thumb Usability is Fragile

50%+ of users misinterpret dual-point sliders (Baymard). Mitigation requires: always pair with text input fields, use non-linear scales, add colored segments between thumbs, enforce minimum distances to prevent overlap, and limit to 4-7 thumbs maximum.

### 6. Performance is Not a Concern for This Scale

A 5-thumb tranche slider generates ~20 shapes per frame -- negligible vs egui's 1-2ms frame budget. The immediate-mode cost only matters at scale (large scroll areas with many widgets). No caching or virtualization needed.

### 7. API Evolution Enables Better Patterns

egui 0.32+ AtomLayout simplifies prefix/suffix decoration. 0.34 per-widget styling enables distinct visual treatments per tranche. Plugin trait (0.33) could enable inspector tooling for development.

## Actionable Steps

### Phase 1: Core Single-Thumb Slider

1. Implement `Widget` trait with `allocate_response(desired_size, Sense::drag())`
2. Map `interact_pointer_pos()` through logarithmic transform to difficulty value
3. Render: rail rect + fill rect + circle thumb via Painter
4. Add `custom_formatter` for difficulty display (e.g., "2^24" or "16.7M H/s")
5. Implement Shift-drag for 10x precision reduction
6. Add `mark_changed()` signaling for parent UI response

### Phase 2: Multi-Thumb Extension

1. Allocate single widget rect, track multiple thumb positions in `ui.memory()`
2. On `drag_started()`: identify nearest thumb via hit-testing (`interact_pointer_pos()` vs thumb center positions)
3. During `dragged()`: update active thumb position with `allowCross: false` constraint
4. Render colored segments between thumbs (one per tranche)
5. Enforce minimum segment width (minimum tranche span)

### Phase 3: Paired Text Input

1. Use DragValue dual-mode pattern: each thumb has an associated text field
2. Clicking the value label enters text-edit mode (focus-based switching)
3. Validate and clamp on text commit; update slider position
4. Format with domain-specific parser (accept "2^24", "16M", raw integers)

### Phase 4: Accessibility and Polish

1. Tab navigation between thumbs using `Memory::move_focus`
2. Arrow keys for discrete stepping (Page Up/Down for 10x)
3. ARIA labels per thumb (not rendered in egui native, but document for future web target)
4. Snap-to-power-of-2 on drag release
5. Live feedback: "This tranche captures ~X% of submitted shares"

## Remaining Research Gaps

1. **Testing strategies** -- No sources found on snapshot testing or interaction simulation for custom egui widgets. The egui test harness (`egui::__run_test_ui`) exists but is undocumented for external use.

2. **Screen reader integration** -- egui has AccessKit integration (experimental), but no practical patterns for custom widget labeling emerged from sources.

3. **Animation and transitions** -- How to animate thumb positions when values change programmatically (e.g., auto-rebalancing tranches). `ctx.request_repaint()` enables continuous animation but no patterns for spring/ease physics.

4. **Real-world open-source examples** -- No substantial open-source multi-thumb egui slider was found. The built-in `Slider` is single-value only. Community examples are single-thumb with minor variations.

5. **Undo/redo for multi-thumb operations** -- Moving one boundary affects adjacent tranches; no egui pattern for transaction-style undo of compound changes.

## Architecture Decision

For the ehash-gui tranche configuration slider:
- Use a **single custom widget** (not composition of built-in Sliders)
- Implement as `struct TrancheSlider` with `impl Widget for TrancheSlider`
- Store thumb positions in `ui.memory()` keyed by widget ID
- Logarithmic value mapping with power-of-2 snapping
- Pair with DragValue text fields below each thumb
- Target 4-7 tranches (matching cognitive load research from tranche-configuration-ui-patterns)

## Articles Compiled

- [[egui-custom-widget-interaction-model]]
- [[egui-custom-slider-rendering-and-layout]]
- [[non-linear-slider-value-mapping]]
- [[multi-thumb-slider-motor-performance]]

## Sources Consulted

| Source | Key Contribution |
|--------|-----------------|
| egui Slider source | Canonical allocate/sense/paint pipeline |
| egui Response source | Drag lifecycle state machine |
| egui DragValue source | Dual-mode pattern, custom_formatter |
| egui releases 0.30-0.34 | API evolution, AtomLayout, per-widget styling |
| egui README (disadvantages) | Performance model, limitations |
| Multi-thumb slider patterns | W3C ARIA, library comparison, usability data |
| Weber-Fechner law | Perceptual basis for non-linear mapping |
| MacKenzie Fitts' Law (1992) | Drag bandwidth, thumb sizing model |
| Accot-Zhai steering law | Track width and drag speed relationship |
