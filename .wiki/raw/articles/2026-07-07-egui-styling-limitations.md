---
title: "egui Styling Limitations and Workarounds"
source: https://github.com/emilk/egui/issues/3284
type: article
tags: [egui, limitations, immediate-mode, theming, animation, comparison]
summary: "Fundamental limitations of egui's immediate-mode approach for styling: no per-widget-type styling (all share 6 properties × 5 states), no cascading/scoping (visuals leak globally), primitive animations (linear f32 only, no easing/keyframes), no responsive sizing on hover, no advanced effects per-widget. Comparison with Iced's per-widget Style system. Workarounds: ThemePlugin (in progress), per-widget semantic traits, custom rendering callbacks."
quality: 4
retrieved: 2026-07-07
---

# egui Styling Limitations and Workarounds

## Core Limitations

### 1. No Per-Widget-Type Styling

All widgets share the same `WidgetVisuals` struct (6 fields) across 5 interaction states. A Button, Checkbox, Slider, and TextEdit all use identical styling parameters. Compare with Iced where `button::Style` has completely different fields from `checkbox::Style`.

**Current egui** (shared by ALL widgets):
```rust
pub struct WidgetVisuals {
    pub bg_fill: Color32,
    pub weak_bg_fill: Color32,
    pub bg_stroke: Stroke,
    pub corner_radius: CornerRadius,
    pub fg_stroke: Stroke,
    pub expansion: f32,
}
```

**What Iced provides** (per-widget):
```rust
// button::Style
pub struct Style {
    pub background: Option<Background>,
    pub text_color: Color,
    pub border: Border,
    pub shadow: Shadow,
    pub snap: bool,
}
// Each widget has its own Style struct with relevant fields
```

### 2. No Cascading or Scoping

Style changes leak globally. `ui.set_visuals()` in 0.34+ affects the entire app, not just the local scope. Neither `ui.scope()` nor `ui.child_ui()` reliably isolates visual state.

```rust
// This BREAKS in egui 0.34.1:
ctx.set_visuals(panel_visuals());
SidePanel::left("side").show(ctx, |ui| { /* themed */ });
ctx.set_visuals(default_visuals());
CentralPanel::default().show(ctx, |ui| { /* should be default, but leaks */ });
```

CSS equivalent trivially handles this with specificity and containment. egui has no equivalent until the Classes + ThemePlugin system ships.

### 3. Primitive Animation System

egui's entire animation capability:

```rust
animate_bool(ctx, id, bool, duration) -> f32  // 0.0..=1.0, linear only
animate_value(ctx, id, target, duration) -> f32  // linear interpolation
```

**Missing vs CSS transitions**:
- No easing functions (ease-in, ease-out, cubic-bezier)
- No keyframes
- No animation composition or chaining
- No per-property durations (single global `animation_time`)
- No animation delay
- Cannot animate colors, vectors, or complex types natively
- Float-only values

**Workaround**: egui-theme-lerp provides smooth theme transitions by interpolating entire Visuals structs per-frame. Custom easing requires manual implementation with `ctx.request_repaint()`.

### 4. No Responsive Sizing on Interaction

Widgets cannot change size based on interaction state. A button cannot grow on hover — only colors change. This is architectural: widgets allocate space first, then query response. The pre-interaction style query (issue #7586) addresses this but is not yet standard.

### 5. No Advanced Effects Per Widget

WidgetVisuals cannot express:
- Inner shadows
- Multiple strokes/borders
- Gradient fills
- Blur/glassmorphism
- Animated transitions between states
- Per-corner different radii (CornerRadius now supports this, but other effects don't)

**Workaround**: `Shape::Callback` for GPU shader effects, custom painting via `ui.painter()`, or Frame's two-phase API for dynamic coloring.

### 6. No Theme Inheritance/Composition

Cannot compose themes: "I want the dark theme but with a different accent color" requires cloning the entire Visuals and manually overriding 30+ fields.

**Workaround**: catppuccin-egui pattern — clone old visuals, selectively override. egui-aesthetix trait — define ~15 semantic values, derive the rest.

### 7. Undocumented Field Relationships

Community complaint: "relationships between things like 'default text color' and 'noninteractive background stroke color' don't seem to be well-documented." Properties are "confusingly fine-grained, with little and sometimes overloaded semantic meaning."

**Workaround**: egui-themer (visual editor) for empirical discovery. egui_colors (12-step Radix mapping) documents the semantic relationships explicitly.

## Comparison with Retained-Mode Frameworks

| Capability | egui (today) | Iced | Slint | CSS (web) |
|-----------|-------------|------|-------|-----------|
| Per-widget style structs | No (shared) | Yes | Yes | Yes |
| Cascading/inheritance | No | Partial | Yes | Yes |
| Scoped styles | Broken in 0.34 | Yes | Yes | Yes |
| Animations | Linear f32 only | State-based | Property animations | Full keyframes |
| Responsive sizing | No | Layout system | Layout system | Flexbox/Grid |
| Class selectors | Basic (0.35+) | — | — | Full CSS selectors |
| Theme composition | Manual clone | Custom struct | Token system | CSS variables |
| Effects (blur, shadow) | Frame shadow only | — | — | Full filter/backdrop |

## What's Coming (Timeline)

1. **Shipped (0.34-0.35)**: Per-widget style, Classes, CSS-like Shadow
2. **In progress (PR #8153)**: ThemePlugin — register custom style engines per widget type
3. **Planned**: Hierarchical class system in StyleModifiers
4. **Future**: CSS rule engine as separate opt-in crate

## Practical Workaround Strategy

For apps shipping TODAY:

1. **Use catppuccin-egui or egui-aesthetix** for base theming (one-liner)
2. **Build custom widgets** with per-widget semantic style structs (Styled trait pattern)
3. **Use Frame's two-phase API** for interactive visual feedback
4. **Use egui_flex** (via egui-shadcn) for modern layouts
5. **Use Shape::Callback** for advanced GPU effects
6. **Avoid global `set_visuals()`** mid-frame — use `ctx.set_visuals_of()` at frame start only
7. **Wait for ThemePlugin** (PR #8153) before building complex multi-region themes
