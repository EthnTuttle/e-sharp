---
title: "Modern UI Patterns for egui"
source: https://github.com/stephenberry/egui-elegance
type: article
tags: [egui, ui-patterns, cards, shadows, layouts, flexbox, dashboard, modern-ui]
summary: "Practical patterns for making egui apps look modern: card containers via Frame (fill+radius+shadow+stroke), flexbox layouts via egui_flex, typography hierarchy, spacing systems for breathing room, dynamic state styling via two-phase Frame API, component library approaches (egui-elegance, egui-shadcn), and custom rendering escape hatches for advanced effects."
quality: 4
retrieved: 2026-07-07
---

# Modern UI Patterns for egui

## Card Layout Pattern

The fundamental building block for modern-looking egui apps. Uses `Frame` with fill + corner_radius + shadow + stroke:

```rust
egui::Frame::new()
    .fill(Color32::from_rgb(30, 30, 40))
    .corner_radius(12.0)
    .inner_margin(16.0)
    .shadow(Shadow {
        offset: Vec2::new(0.0, 2.0),
        blur: 8.0,
        spread: 0.0,
        color: Color32::from_black_alpha(40),
    })
    .stroke(Stroke::new(1.0, Color32::from_white_alpha(10)))
    .show(ui, |ui| {
        ui.heading("Card Title");
        ui.label("Card content here");
    });
```

### Themed Card via egui-elegance

```rust
Card::new()
    .heading("Dashboard")
    .padding(16.0)
    .fill(theme.palette.card)
    .corner_radius(8.0)
    .bordered(true)
    .show(ui, |ui| { /* content */ });
```

## Flexbox Layouts (egui_flex)

Used by egui-shadcn for gap/grow/wrap-based dashboard layouts within immediate mode:

```rust
// Chainable API for responsive layouts
egui_flex::Flex::horizontal()
    .gap(8.0)
    .wrap(true)
    .show(ui, |flex| {
        flex.item().grow(1.0).show(|ui| { /* card 1 */ });
        flex.item().grow(1.0).show(|ui| { /* card 2 */ });
        flex.item().grow(1.0).show(|ui| { /* card 3 */ });
    });
```

## Typography Hierarchy

Map TextStyle variants to deliberate font sizes for visual hierarchy:

```rust
let mut text_styles = BTreeMap::new();
text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
text_styles.insert(TextStyle::Button, FontId::proportional(14.0));
text_styles.insert(TextStyle::Heading, FontId::proportional(22.0));
text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0));
style.text_styles = text_styles;
```

egui-elegance Typography struct: body, button, label, small, heading, monospace font sizes — all configurable per theme.

## Spacing System for Breathing Room

Override spacing defaults for a more open, modern feel:

```rust
style.spacing.item_spacing = Vec2::new(12.0, 8.0);  // default: (8, 3)
style.spacing.button_padding = Vec2::new(12.0, 6.0); // default: (4, 1)
style.spacing.window_margin = Margin::same(16.0);
style.spacing.interact_size = Vec2::new(40.0, 20.0); // min touch target
```

## Dynamic State Styling

Use Frame's two-phase begin/paint API for hover/active visual feedback:

```rust
let frame = Frame::NONE
    .fill(Color32::from_gray(35))
    .corner_radius(8.0);
let mut prepared = frame.begin(ui);

let response = prepared.content_ui.label("Interactive card");

if response.hovered() {
    prepared.frame.fill = Color32::from_gray(45);
    prepared.frame.stroke = Stroke::new(1.0, Color32::from_rgb(100, 150, 255));
}

prepared.paint(ui);
```

## Centralized Theme Palette Pattern

All modern egui apps that look good use a centralized palette:

```rust
struct AppPalette {
    // Surfaces
    background: Color32,
    card: Color32,
    input: Color32,
    // Text hierarchy
    text_primary: Color32,
    text_secondary: Color32,
    text_muted: Color32,
    // Accents (with hover variants)
    accent: Color32,
    accent_hover: Color32,
    // Semantic
    success: Color32,
    danger: Color32,
    warning: Color32,
    // Focus
    focus_ring: Color32,
}
```

Theme separation: changing `palette.focus` recolors all active states globally. Dark/light paired themes cause no layout shifts.

## Dashboard Layout Patterns

### Sidebar + Main Content

```rust
SidePanel::left("nav")
    .resizable(false)
    .default_width(200.0)
    .frame(Frame::new().fill(theme.surface_dark))
    .show(ctx, |ui| { /* navigation */ });

CentralPanel::default()
    .frame(Frame::new().fill(theme.background).inner_margin(24.0))
    .show(ctx, |ui| { /* dashboard cards */ });
```

### Stat Cards (KPI Row)

egui-elegance StatCard: value + label + optional sparkline + trend indicator. Multiple stat cards in a horizontal layout for dashboards.

## Custom Rendering Escape Hatch

For effects beyond egui's built-in capabilities (glassmorphism, blur, gradients):

- `Shape::Callback` enables arbitrary GPU commands during render pass
- WGPU backend: `egui_wgpu::CallbackTrait` (prepare, finish_prepare, paint)
- Glow backend: `egui_glow::CallbackFn` for OpenGL/WebGL
- Use cases: 3D scenes, custom shaders, blur effects, external renderer integration

## Component Library Comparison

| Library | Components | Themes | Layout | Best For |
|---------|-----------|--------|--------|----------|
| egui-elegance | 50+ | 4 (paired dark/light) | Built-in cards/modals | Full modern app |
| egui-shadcn | 60+ | Light/Dark | egui_flex (flexbox) | Web-pattern port |
| catppuccin-egui | — (colors only) | 4 palettes | — | Quick theme swap |
| egui-aesthetix | — (Style only) | 5 (with trait) | — | Custom brand themes |

## Anti-Patterns

1. **Global style mutation without restore** — leaks across panels (especially post-0.34)
2. **Ignoring interact_size** — tiny click targets feel broken
3. **No shadow or stroke on cards** — everything blends together
4. **Default item_spacing** — feels cramped in modern contexts
5. **Monochrome widget states** — hovered/active should have distinct accent colors
