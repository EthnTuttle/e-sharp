---
title: "egui CSS-like Styling Roadmap and Future"
type: concept
tags: [egui, css, theming, roadmap, theme-plugin, classes]
created: 2026-07-07
updated: 2026-07-07
confidence: high
sources:
  - "[[2026-07-07-egui-css-styling-roadmap]]"
  - "[[2026-07-07-egui-style-visuals-api-reference]]"
summary: "emilk's multi-phase plan for CSS-like styling: per-widget WidgetStyle structs (done), Classes/HasClasses (0.35, done), ThemePlugin trait (PR #8153, in progress), hierarchical class system (planned), CSS rule engine crate (future). Fundamental paradigm shift: pre-interaction style query enables size changes on hover."
---

# egui CSS-like Styling Roadmap and Future

## The Problem (Today)

> "There is no convenient way of changing the styling of a portion of the UI, except for changing out or modifying the Style temporarily, and then changing it back." — emilk

All widgets share one `WidgetVisuals` struct. No per-widget-type styles, no cascading, no selectors, no class-based targeting. Style changes leak globally.

## Roadmap (Issue #3284)

### Done

1. **CSS-like Shadow** (0.30) — offset, spread, blur matching CSS box-shadow
2. **StrokeKind** (0.31) — inside/outside/centered stroke positioning
3. **Per-widget style** (0.34) — individual widget instances with distinct visuals
4. **Classes** (0.35) — `HasClasses` trait, `UiBuilder::with_class()`, stack query

### In Progress

5. **ThemePlugin** (PR #8153, Jul 2026) — trait-based style engines registered per widget type:
```rust
trait ThemePlugin {
    fn widget_visuals(&self, modifiers: &StyleModifiers) -> WidgetStyle;
}
ui.add_theme::<ButtonStyle>(&mycustomengine);
```

### Planned

6. **Cache ThemePlugin output** — performance optimization
7. **Hierarchical class system** — CSS-like specificity via StyleModifiers
8. **CSS rule engine** — separate opt-in crate with selector syntax

## Key Architecture Decisions

### WidgetStyle (Target for All Widgets)

```rust
pub struct WidgetStyle {
    pub frame: Frame,       // background, stroke, margin, shadow
    pub text: TextStyle,    // font, size, underline
    pub stroke: Stroke,     // foreground (checkmark, etc.)
}
```

### StyleModifiers (Plugin Input)

Queries consider multiple dimensions simultaneously:
- Widget type (button, slider, checkbox...)
- Interaction state (disabled, inactive, active, hovered)
- Text modifier (header, small, weak, strong, code)
- Per-Ui class ("settings_panel")
- Per-widget class ("exit_button")

### Pre-Interaction Style Query (Paradigm Shift)

Old: allocate fixed size → color based on Response
New: query style BEFORE interaction → size/spacing can change on hover

```rust
fn button_ui(ui: &mut Ui, text: &str) {
    let id = ui.next_auto_id();
    let response = ui.ctx().read_response(id);
    let state = response.map(|r| r.widget_state()).unwrap_or(WidgetState::Inactive);
    let style: ButtonStyle = ui.style().button_style(state);
    // now allocate using style-derived dimensions
}
```

### Classes System (Shipped 0.35)

```rust
// Container classes
ui.scope_builder(UiBuilder::new().with_class("sidebar"), |ui| {
    ui.label("I'm in the sidebar class");
});

// Widget query
let in_sidebar = ui.stack().iter().any(|s| s.classes.has("sidebar"));
```

Classes are consumed by the ThemePlugin (when it lands) to compute styles. Until then, they're queryable manually for custom widget logic.

## Community Workaround (Available Now)

The `Styled` trait pattern for per-widget semantic style structs:

```rust
pub trait Styled {
    type Style;
    fn styled<S: Into<Self::Style>>(mut self, style: S) -> Self;
}

// Each custom widget defines its own style struct
// Defaults derive from &egui::Style for theme consistency
// Per-instance overrides via .styled(custom)
```

## Implications for ehash-forge

The ThemePlugin PR (#8153) is the key milestone to watch. Once merged:
- Register a custom theme engine that knows about ehash-specific widget classes
- Use Classes to tag panels ("mining_panel", "wallet_panel") with distinct visual treatments
- Per-widget styles for custom sliders already work (0.34+)

Until then: use catppuccin-egui or egui-aesthetix for base theming + the Styled trait pattern for custom widgets.

## See Also

- [[egui-theming-and-style-system]] — Current stable API reference
- [[egui-styling-limitations-and-workarounds]] — What's missing and workarounds
- [[egui-custom-widget-interaction-model]] — Widget interaction patterns
