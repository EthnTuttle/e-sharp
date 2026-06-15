---
title: "egui Custom Slider Rendering and Layout"
type: concept
tags: [egui, painter, rendering, atom-layout, slider, performance, custom-controls, ehash-gui]
volatility: warm
created: 2026-06-06
updated: 2026-06-06
confidence: high
sources:
  - 2026-06-06-egui-slider-widget-source
  - 2026-06-06-egui-releases-0-30-0-34-widget-api
  - 2026-06-06-egui-immediate-mode-disadvantages
  - 2026-06-06-egui-dragvalue-dual-mode-pattern
summary: "Painter API usage for custom slider rendering (rail, fill, thumb shapes), AtomLayout system for composable widget internals, performance constraints of immediate-mode custom painting, and strategies for multi-segment range visualization."
---

# egui Custom Slider Rendering and Layout

> Custom slider widgets render via the Painter API (rect_filled, CircleShape, stroke) and can leverage the AtomLayout system (0.32+) for composable prefix/suffix decoration. Immediate-mode repainting means every frame recalculates layout, making rendering efficiency important for complex multi-thumb controls.

## Painter API for Slider Rendering

The built-in Slider renders three visual elements per frame:

### Rail (track background)
```rust
ui.painter().rect_filled(rail_rect, corner_radius, widget_visuals.inactive.bg_fill);
```

### Trailing Fill (value indicator)
Adjust rect bounds from rail start to current thumb position:
```rust
let fill_rect = Rect::from_min_max(rail_rect.min, pos2(thumb_center_x, rail_rect.max.y));
ui.painter().rect_filled(fill_rect, corner_radius, active_fill_color);
```

### Thumb (handle)
```rust
// Circular thumb
epaint::CircleShape { center, radius, fill, stroke }

// Or rectangular thumb
ui.painter().rect(thumb_rect, corner_radius, fill, Stroke::new(width, color));
```

### StrokeKind (0.31+ breaking change)
All `Painter::rect` calls must specify stroke positioning since egui 0.31:
- `StrokeKind::Inside` -- stroke drawn inside the rect bounds
- `StrokeKind::Outside` -- stroke extends beyond rect bounds
- `StrokeKind::Centered` -- stroke straddles the rect edge

### Multi-Segment Rendering (for range controls)
For tranche-boundary sliders with colored segments between thumbs:
```
For each segment i in 0..num_thumbs+1:
    segment_rect = Rect from thumb[i-1].x to thumb[i].x
    painter.rect_filled(segment_rect, radius, segment_colors[i])
```

## AtomLayout System (0.32+)

AtomLayout provides composable building blocks that eliminate manual geometry for prefix/suffix decoration:

```rust
atoms.extend_left(prefix.into_atoms());   // e.g., "Diff: " label
atoms.extend_right(suffix.into_atoms());  // e.g., " H/s" unit

// During render, map over atoms replacing value atom with formatted RichText
```

The DragValue widget demonstrates this: it renders a formatted numeric value with optional prefix/suffix, all positioned by the Atom system rather than manual rect math.

For custom sliders, AtomLayout enables:
- Value labels beside thumbs without manual text positioning
- Unit suffixes that flow naturally with widget width
- Composable widget decoration (icons, badges, status indicators)

## Per-Widget Styling (0.34+)

egui 0.34 introduces per-widget style overrides, enabling individual slider instances to have distinct visual treatments without global style mutations:

- Custom fill colors per tranche segment
- Different thumb shapes for different interaction states
- Hover/active visual feedback specific to each thumb in a multi-thumb control

## Performance Constraints

### Immediate-Mode Repainting Cost
- Full layout recalculation every frame (no retained-mode cache)
- CPU scales linearly with UI complexity
- egui typically takes 1-2ms per frame but only repaints on interaction or animation
- Custom painting adds per-frame cost that built-in widgets avoid through optimized paths

### Mitigation Strategies
1. **Repaint scheduling**: egui only repaints when `ctx.request_repaint()` is called or interaction occurs -- idle widgets cost nothing
2. **Avoid unnecessary passes**: `Context::request_discard` triggers extra layout passes (expensive); avoid for slider widgets where first-frame jitter is tolerable
3. **Tessellator efficiency**: 0.31 improvements reduce vertex count; use simple shapes (rects, circles) over complex paths
4. **Scroll area caution**: Very large widget lists in scroll areas recalculate all content each frame; paginate or virtualize if displaying many slider rows

### For Multi-Thumb Range Controls
A tranche-boundary slider with 4-7 thumbs remains well within performance budget:
- Each thumb: 1 circle shape + 1 rect (fill segment) = minimal tessellation
- Rail: 1 rect
- Labels: text rendering (already optimized in egui)
- Total: ~20 shapes per frame for a 5-thumb slider -- negligible vs the 1-2ms frame budget

## Layout Sizing

```rust
let desired_size = match orientation {
    Horizontal => vec2(ui.spacing().slider_width, thickness),
    Vertical => vec2(thickness, ui.spacing().slider_width),
};
```

For custom range controls, override `slider_width` with the available space or a fixed minimum width that ensures thumb targets meet motor-performance requirements (see [[multi-thumb-slider-motor-performance]]).

## See Also

- [[egui-custom-widget-interaction-model]] -- allocate/sense/respond pipeline preceding rendering
- [[multi-thumb-slider-motor-performance]] -- Fitts' Law sizing for thumb targets
- [[non-linear-slider-value-mapping]] -- how to transform positions to domain values before rendering fill
- [[tranche-configuration-ui-patterns]] -- application context showing multi-segment rendering needs
- [[egui-daemon-dashboard-architecture]] -- broader app architecture

## Sources

- [egui Slider source](../../../raw/articles/2026-06-06-egui-slider-widget-source.md)
- [egui releases 0.30-0.34](../../../raw/articles/2026-06-06-egui-releases-0-30-0-34-widget-api.md)
- [egui immediate-mode disadvantages](../../../raw/articles/2026-06-06-egui-immediate-mode-disadvantages.md)
- [egui DragValue dual-mode pattern](../../../raw/articles/2026-06-06-egui-dragvalue-dual-mode-pattern.md)
