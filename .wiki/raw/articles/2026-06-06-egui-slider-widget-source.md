---
title: "egui Built-in Slider Widget Source Code (emilk/egui slider.rs)"
source: https://github.com/emilk/egui/blob/master/crates/egui/src/widgets/slider.rs
type: article
tags: [egui, slider, widget, source-code, implementation, technical]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "Reference implementation showing the canonical egui slider pattern: allocate_response(desired_size, Sense::drag()) -> interact_pointer_pos() -> remap_clamp to value -> Painter rect_filled/CircleShape rendering."
---

# egui Built-in Slider Widget Source Code (emilk/egui slider.rs)

## Key Findings

- allocate_response(desired_size, Sense::drag()) is the fundamental pattern for requesting interactive screen space
- response.interact_pointer_pos() provides the pointer position during click or drag for value mapping
- Value conversion uses remap_clamp from position_range to 0.0..=1.0 normalized space then to domain value
- Painter API uses rect_filled for rail/trailing-fill and CircleShape/rect for handle rendering
- The pattern is: allocate -> check interaction -> map input to value -> update state -> render via Painter

## Content

The Slider implements Widget trait through add_contents() which: (1) allocates space via allocate_slider_space using ui.allocate_response(desired_size, Sense::drag()), (2) handles interaction in slider_ui() checking response.interact_pointer_pos() to map screen position to value via value_from_position(), (3) renders with Painter using rect_filled for rail, trailing fill rect, and CircleShape/rect for handle. Key code patterns:

```rust
fn allocate_slider_space(&self, ui: &mut Ui, thickness: f32) -> Response {
    let desired_size = match self.orientation {
        SliderOrientation::Horizontal => vec2(ui.spacing().slider_width, thickness),
        SliderOrientation::Vertical => vec2(thickness, ui.spacing().slider_width),
    };
    ui.allocate_response(desired_size, Sense::drag())
}
```

Interaction: if let Some(pointer_position_2d) = response.interact_pointer_pos() { let new_value = self.value_from_position(position, position_range); self.set_value(new_value); }

Value mapping: fn value_from_position(&self, position: f32, position_range: Rangef) -> f64 { let normalized = remap_clamp(position, position_range, 0.0..=1.0) as f64; value_from_normalized(normalized, self.range(), &self.spec) }

Painter rendering: ui.painter().rect_filled(rail_rect, corner_radius, widget_visuals.inactive.bg_fill); Handle via epaint::CircleShape { center, radius, fill, stroke } or rect() for rectangular handles. Trailing fill adjusts rect bounds to center position. Keyboard input via ui.input() for arrow keys.
