---
title: "egui Theming and Style System"
type: concept
tags: [egui, theming, style, visuals, dark-mode, light-mode]
created: 2026-07-07
updated: 2026-07-07
confidence: high
sources:
  - "[[2026-07-07-egui-style-visuals-api-reference]]"
  - "[[2026-07-07-egui-theming-crates-landscape]]"
  - "[[2026-07-07-egui-css-styling-roadmap]]"
summary: "egui's styling system: Style→Visuals→Widgets hierarchy, 5 interaction states × 6 properties, dark/light factory methods, ThemePreference API (0.31+), Frame container styling, Shadow (CSS-like since 0.30), community theming crates landscape."
---

# egui Theming and Style System

## Architecture

egui's styling is structured as a hierarchy:

```
Style
├── text_styles: BTreeMap<TextStyle, FontId>  (Small, Body, Monospace, Button, Heading)
├── spacing: Spacing  (item_spacing, button_padding, interact_size, margins...)
├── interaction: Interaction  (sense areas, tooltips)
├── visuals: Visuals  (colors, widget states, shadows)
└── animation_time: f32
```

**Visuals** is the primary theming layer — 30+ fields controlling all appearance. The key sub-struct is `Widgets`, which holds `WidgetVisuals` for 5 interaction states: noninteractive, inactive, hovered, active, open.

Each `WidgetVisuals` provides 6 properties: `bg_fill`, `weak_bg_fill`, `bg_stroke`, `corner_radius`, `fg_stroke`, `expansion`. These are shared by ALL widget types (buttons, checkboxes, sliders all use the same struct).

## Theme Switching (egui 0.31+)

```rust
ctx.set_theme(ThemePreference::Dark);
ctx.set_theme(ThemePreference::System);    // follow OS
ctx.set_visuals(Visuals::dark());          // direct set
ctx.set_visuals_of(Theme::Dark, custom);   // per-theme customization
ctx.all_styles_mut(|style| { /* modify both themes */ });
```

Built-in radio widget: `ThemePreference::System.radio_buttons(ui);`

## Frame: The Styled Container Primitive

```rust
Frame {
    inner_margin: Margin,        // padding
    fill: Color32,               // background
    stroke: Stroke,              // border
    corner_radius: CornerRadius, // rounding
    outer_margin: Margin,        // margin
    shadow: Shadow,              // drop shadow (offset, blur, spread, color)
}
```

Presets: `Frame::group()`, `Frame::window()`, `Frame::popup()`, `Frame::menu()`, `Frame::canvas()`.

Dynamic styling via two-phase API (`begin()`/`paint()`) enables hover-reactive containers.

## Theming Approaches (Crate Landscape)

| Crate | Approach | Use Case |
|-------|----------|----------|
| catppuccin-egui | Palette mapping, one-liner | Quick beautiful pastel themes |
| egui-aesthetix | Trait (~15 methods → full Style) | Custom brand themes |
| egui_colors | Radix 12-step scale + APCA contrast | Accessible algorithmic palettes |
| egui-elegance | 50+ widgets + 4 paired themes | Full modern component library |
| egui-shadcn | 60+ components + flexbox | Web design system port |
| egui-themer | Visual editor, JSON/Rust export | Theme exploration and design |
| egui-theme-lerp | Animated Visuals interpolation | Smooth theme transitions |

### catppuccin-egui Pattern (Canonical)

```rust
catppuccin_egui::set_theme(&ctx, catppuccin_egui::MOCHA);
```

Internally: clones existing visuals, maps catppuccin palette colors to specific egui fields (surface0→inactive, surface2→hovered, etc.), preserves spacing/interaction.

### egui-aesthetix Pattern (Best for Custom Themes)

Implement `Aesthetix` trait with ~15 semantic color/spacing values → default implementations build the full `Style`. Cleanest architecture for app-specific branding.

### egui_colors Pattern (Accessibility-First)

Generates 12-step color scales from a single base color using OkHsl + APCA contrast validation. Each step maps to a specific egui Visuals field (step 0→app_background, step 8→selection, step 11→high-contrast text).

## Recent Evolution (0.30→0.35)

- **0.30**: CSS-like Shadow (offset, spread, blur)
- **0.31**: CornerRadius rename, StrokeKind (inside/outside/centered), sub-pixel alignment
- **0.32**: Text sharpness, pixel-perfect decorations
- **0.33**: Plugin trait, weak_text_alpha, text_edit_bg_color
- **0.34**: Font hinting (skrifa+vello_cpu), per-widget style, ScrollArea edge fade
- **0.35**: Classes system (HasClasses trait), IME composition visuals, font hinting config

## See Also

- [[egui-css-styling-roadmap-and-future]] — ThemePlugin, per-widget styles, CSS engine plans
- [[egui-modern-ui-design-patterns]] — Card layouts, flexbox, dashboard patterns
- [[egui-styling-limitations-and-workarounds]] — What egui can't do and how to work around it
- [[egui-custom-slider-rendering-and-layout]] — Custom painting for widget internals
