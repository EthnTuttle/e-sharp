---
title: "egui CSS-like Styling Roadmap (Issue #3284)"
source: https://github.com/emilk/egui/issues/3284
type: article
tags: [egui, css, theming, roadmap, theme-plugin, classes, per-widget-style]
summary: "emilk's comprehensive roadmap for CSS-like styling in egui. Current state: per-widget style (0.34), Classes (0.35), ThemePlugin PR open (Jul 2026). Future: hierarchical class system, CSS rule engine as opt-in crate. Community workarounds: per-widget semantic style structs, egui_css POC. Fundamental limitations of immediate-mode for cascading styles."
quality: 5
retrieved: 2026-07-07
---

# egui CSS-like Styling Roadmap

## Current Limitations (As Acknowledged by emilk)

> "There is no convenient way of changing the styling of a portion of the UI, except for changing out or modifying the Style temporarily, and then changing it back."

All widgets share the same 5 `WidgetVisuals` states (noninteractive, inactive, hovered, active, open) with only 6 properties each. No per-widget-type styling (ButtonStyle vs CheckboxStyle), no cascading, no selectors, no class-based targeting.

## Roadmap Action Plan (Status as of July 2026)

- [x] Widget interaction processing at frame start (issue #3936)
- [x] CSS-like Shadow with offset, spread, blur (PR #4232, egui 0.30)
- [x] Border/stroke positioning: StrokeKind inside/outside/centered (egui 0.31)
- [x] Per-widget style implementation (issue #7586, PR #7667 — egui 0.34)
- [x] Classes system: HasClasses trait (PR #7843 — egui 0.35, Jun 2026)
- [ ] ThemePlugin system for WidgetStyle selection (PR #8153, open Jul 2026)
- [ ] Cache ThemePlugin output
- [ ] Hierarchical class system in StyleModifiers
- [ ] CSS rule engine as separate, opt-in crate

## Proposed Architecture

### WidgetStyle (Target for All Widgets)

```rust
pub struct WidgetStyle {
    pub frame: Frame,       // background, stroke, margin, shadow
    pub text: TextStyle,    // font, size, underline
    pub stroke: Stroke,     // color and width (checkbox checkmark, etc.)
}
```

### Per-Widget Style Structs (Issue #7586)

```rust
pub struct ButtonStyle {
    pub frame: Frame,
    pub text: TextVisuals,
}

pub struct CheckboxStyle {
    pub frame: Frame,
    pub text: TextVisuals,
    pub checkbox_width: f32,
    pub checkbox_frame: Frame,
    pub stroke: Stroke,
}

pub struct SeparatorStyle {
    pub size: f32,
    pub stroke: Stroke,
}

pub enum WidgetState {
    Noninteractive,
    Inactive,
    Hovered,
    Active,
}
```

### ThemePlugin Trait (PR #8153, In Progress)

```rust
trait ThemePlugin {
    fn widget_visuals(&self, modifiers: &StyleModifiers) -> WidgetStyle;
}

// Registration:
ui.add_theme::<ButtonStyle>(&mycustomengine);
```

### StyleModifiers (What the Plugin Receives)

- Widget type (button, slider, label, checkbox...)
- Interaction state (disabled, inactive, active, hovered)
- Text modifier (header, small, weak, strong, code)
- Per-Ui class ("settings_panel")
- Per-widget class ("exit_button")

### Classes System (Merged, egui 0.35)

```rust
// Add classes to container:
ui.scope_builder(UiBuilder::new().with_class("my_container"), |ui| {
    // widgets inside
});

// Query classes from within a widget:
let in_container = ui.stack().iter().any(|s| s.classes.has("my_container"));
```

## Community Workaround: Per-Widget Semantic Style Structs

Pattern proposed by @SergioRibera (Gorbie project):

```rust
pub trait Styled {
    type Style;
    fn set_style(&mut self, style: Option<Self::Style>);
    fn styled<S: Into<Self::Style>>(mut self, style: S) -> Self where Self: Sized {
        self.set_style(Some(style.into()));
        self
    }
}

#[derive(Copy, Clone)]
pub struct GorbieSliderStyle {
    pub rail_bg: Color32,
    pub rail_fill: Color32,
    pub rail_thickness: f32,
    pub knob_fill: Color32,
    pub knob_radius: f32,
    pub shadow_color: Color32,
    pub shadow_offset: Vec2,
    pub focus_ring_color: Color32,
    pub focus_ring_width: f32,
}

// Derive defaults from egui Style for theme consistency:
impl From<&egui::Style> for GorbieSliderStyle {
    fn from(s: &egui::Style) -> Self { /* ... */ }
}

// Usage:
ui.add(GSlider::new(&mut value, 0.0..=1.0));                 // theme-derived
ui.add(GSlider::new(&mut value, 0.0..=1.0).styled(custom));  // override
```

## Key Paradigm Shift: Pre-Interaction Style Query

Previous: widgets allocate fixed size, then color differently based on Response.
New: widgets query style BEFORE interaction, enabling size changes on hover.

```rust
fn button_ui(ui: &mut Ui, text: &str) {
    let id = ui.next_auto_id();
    let response: OptionResponse = ui.ctx().read_response(id);
    let state = response.map(|r| r.widget_state()).unwrap_or(WidgetState::Inactive);
    let style: ButtonStyle = ui.style().button_style(state);
    // format text according to style.text
    // allocate space using galley + style margins
    // paint with style.frame
}
```

## Comparison: Radix Color System Reference

emilk references the Radix color system as the model for color palettes:
- Indexed by brightness and opacity
- Dark/light variants swap color tables while keeping coordinate indices the same
- egui_colors crate implements this with APCA contrast validation

## Timeline Estimate

- Phase 1 (done): Per-widget styles, WidgetStyle struct refactor
- Phase 2 (in progress): ThemePlugin trait, StyleModifiers, class consumption
- Phase 3 (future): Hierarchical class system, caching
- Phase 4 (future): CSS rule engine as separate opt-in crate

## Visuals Scoping Issue (Regression in 0.34, Issue #8074)

`ui.set_visuals()` leaks globally in 0.34.1 — neither `ui.scope()` nor `ui.child_ui()` properly isolates visual state. This demonstrates why the Classes/ThemePlugin architecture is needed for reliable per-region theming.

Previously working pattern (0.33.3):
```rust
ctx.set_visuals(panel_visuals());
SidePanel::left("side").show(ctx, |ui| { /* themed panel */ });
ctx.set_visuals(default_visuals());
CentralPanel::default().show(ctx, |ui| { /* default panel */ });
```
