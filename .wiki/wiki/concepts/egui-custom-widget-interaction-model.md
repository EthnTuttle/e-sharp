---
title: "egui Custom Widget Interaction Model"
type: concept
tags: [egui, widget-trait, interaction, drag, state-machine, response, custom-controls, ehash-gui]
volatility: warm
created: 2026-06-06
updated: 2026-06-06
confidence: high
sources:
  - 2026-06-06-egui-slider-widget-source
  - 2026-06-06-egui-response-interaction-state
  - 2026-06-06-egui-dragvalue-dual-mode-pattern
  - 2026-06-06-egui-releases-0-30-0-34-widget-api
summary: "Complete interaction model for custom egui widgets: Widget trait implementation pattern (allocate, sense, respond), Response state machine (drag_started/dragged/drag_stopped lifecycle), DragValue dual-mode pattern, and coordinate-to-value mapping via interact_pointer_pos()."
---

# egui Custom Widget Interaction Model

> Custom interactive controls in egui follow a strict allocate-sense-respond-paint pipeline. The Response struct exposes a frame-accurate drag lifecycle, and DragValue demonstrates the canonical dual-mode (drag vs text-edit) state machine pattern for numeric controls.

## Widget Trait Implementation Pattern

The canonical pattern extracted from the built-in Slider source:

```
1. Allocate space:     ui.allocate_response(desired_size, Sense::drag())
2. Check interaction:  response.interact_pointer_pos() -> Option<Pos2>
3. Map to value:       remap_clamp(position, position_range, 0.0..=1.0) -> normalized
4. Update state:       set_value(value_from_normalized(normalized, range, spec))
5. Signal change:      response.mark_changed()
6. Render:             ui.painter().rect_filled(...) / CircleShape / etc.
```

The `Sense` parameter at allocation time determines what interactions the widget can receive. For sliders and range controls, `Sense::drag()` is the fundamental choice. `Sense::click_and_drag()` adds click detection but introduces latency as egui must distinguish click initiation from drag start.

## Response State Machine

The Response struct provides twelve boolean flags for frame-accurate interaction detection:

### Drag Lifecycle (three-state)

- `drag_started()` -- true only on the first frame of a drag
- `dragged()` -- true while actively dragging (every frame during drag)
- `drag_stopped()` -- true on the release frame

### Position and Delta

- `interact_pointer_pos() -> Option<Pos2>` -- pointer position during click or drag (critical for coordinate-to-value mapping)
- `drag_delta() -> Vec2` -- frame-to-frame movement vector
- `total_drag_delta() -> Option<Vec2>` -- cumulative displacement from drag start

### Auxiliary States

- `hovered()` -- pointer hovers or widget was clicked
- `has_focus()` -- keyboard focus for text-editing mode
- `contains_pointer()` -- true even if other widgets are being dragged over this one
- `clicked()` -- clicked this frame (mouse/touch/keyboard)
- `changed()` -- underlying data was modified
- `interact(sense)` -- retroactively adds sensing capabilities post-creation (egui 0.30+)

## DragValue Dual-Mode Pattern

DragValue demonstrates how to build controls that switch between drag and text-edit modes sharing a single widget ID:

```
Mode determination:  is_kb_editing = ui.memory(|mem| mem.has_focus(id))
  If focused:        render as TextEdit (editable)
  If not focused:    render as draggable Button

Drag mechanics:
  delta_points = mouse_delta.x - mouse_delta.y  (right/up = increase)
  Full-precision value stored in memory, rounded for display
  Shift modifier reduces speed by 10x for fine control
  smart_aim::best_in_range_f64() snaps to perceptually nice values
```

Key architectural insights:
1. **Unified ID with mode switching** -- single widget ID handles both button and text-edit states via focus rather than separate widget instances
2. **Memory slots for temporary data** -- persist across frames only for the active widget, cleaned up on deactivation
3. **custom_formatter and custom_parser** -- replace entire numeric pipeline without modifying core logic (ideal for hashrate/difficulty domain values)

## Coordinate-to-Value Mapping

The Slider source demonstrates the standard mapping pipeline:

```
screen position (pixels)
    -> remap_clamp(pos, position_range, 0.0..=1.0)  // normalized
    -> value_from_normalized(normalized, range, spec) // domain value
```

For keyboard input, `ui.input()` provides arrow key events, enabling discrete stepping independent of pointer position.

## API Evolution (0.30-0.34) Affecting Custom Widgets

| Version | Feature | Impact on Custom Controls |
|---------|---------|--------------------------|
| 0.30 | `Response::interact(sense)` | Pre-construction interaction queries |
| 0.31 | `StrokeKind` required | All Painter::rect calls must specify stroke positioning |
| 0.32 | AtomLayout system | Dramatically simplifies custom layout math |
| 0.33 | Plugin trait | Widget inspection tooling and hook-based I/O |
| 0.34 | Per-widget styling | Apply custom styles to individual widget instances |

## See Also

- [[egui-custom-slider-rendering-and-layout]] -- Painter API, AtomLayout, rendering pipeline
- [[multi-thumb-slider-motor-performance]] -- Fitts' Law and steering law for sizing interactive targets
- [[non-linear-slider-value-mapping]] -- Weber-Fechner perceptual correctness for value transforms
- [[egui-daemon-dashboard-architecture]] -- broader egui app structure and tokio integration
- [[tranche-configuration-ui-patterns]] -- application context: tranche boundary sliders

## Sources

- [egui Slider source](../../../raw/articles/2026-06-06-egui-slider-widget-source.md)
- [egui Response interaction state](../../../raw/articles/2026-06-06-egui-response-interaction-state.md)
- [egui DragValue dual-mode pattern](../../../raw/articles/2026-06-06-egui-dragvalue-dual-mode-pattern.md)
- [egui releases 0.30-0.34](../../../raw/articles/2026-06-06-egui-releases-0-30-0-34-widget-api.md)
