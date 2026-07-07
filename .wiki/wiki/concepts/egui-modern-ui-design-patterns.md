---
title: "egui Modern UI Design Patterns"
type: concept
tags: [egui, ui-design, cards, dashboard, flexbox, typography, spacing]
created: 2026-07-07
updated: 2026-07-07
confidence: high
sources:
  - "[[2026-07-07-egui-modern-ui-patterns]]"
  - "[[2026-07-07-egui-theming-crates-landscape]]"
summary: "Practical patterns for polished egui apps: card containers (Frame + shadow + radius + stroke), flexbox layouts (egui_flex), typography hierarchy, spacing systems, dynamic state styling (two-phase Frame API), dashboard composition (sidebar + stat cards + content), centralized palette structs, component library selection guide."
---

# egui Modern UI Design Patterns

## Card Container

The card is the fundamental unit of modern UI. In egui, compose via Frame:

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
        ui.heading("Title");
        ui.label("Content");
    });
```

Key ingredients: subtle fill contrast from background, rounded corners (8-12px), soft shadow for elevation, thin border for definition.

## Flexbox Layouts (egui_flex)

`egui_flex` (used by egui-shadcn) provides gap/grow/wrap-based layouts:

```rust
egui_flex::Flex::horizontal()
    .gap(8.0)
    .wrap(true)
    .show(ui, |flex| {
        flex.item().grow(1.0).show(|ui| { /* card */ });
        flex.item().grow(1.0).show(|ui| { /* card */ });
        flex.item().grow(2.0).show(|ui| { /* wide card */ });
    });
```

## Typography System

Create visual hierarchy with deliberate font sizing:

```rust
style.text_styles = [
    (TextStyle::Small, FontId::proportional(11.0)),
    (TextStyle::Body, FontId::proportional(14.0)),
    (TextStyle::Button, FontId::proportional(14.0)),
    (TextStyle::Heading, FontId::proportional(22.0)),
    (TextStyle::Monospace, FontId::monospace(13.0)),
].into();
```

Weak/muted text via `Visuals::weak_text_alpha` (0.33+) or manual `RichText::color()`.

## Spacing for Breathing Room

Default egui spacing feels cramped. Modern apps need air:

```rust
style.spacing.item_spacing = Vec2::new(12.0, 8.0);   // default: (8, 3)
style.spacing.button_padding = Vec2::new(12.0, 6.0);  // default: (4, 1)
style.spacing.window_margin = Margin::same(16.0);
style.spacing.interact_size = Vec2::new(40.0, 22.0);  // min touch target
```

## Dynamic State Styling

Two-phase Frame API for interactive visual feedback:

```rust
let frame = Frame::NONE.fill(Color32::from_gray(35)).corner_radius(8.0);
let mut prepared = frame.begin(ui);
let response = prepared.content_ui.label("Hover me");
if response.hovered() {
    prepared.frame.fill = Color32::from_gray(45);
    prepared.frame.stroke = Stroke::new(1.0, accent_color);
}
prepared.paint(ui);
```

## Centralized Palette

Every polished egui app uses a centralized palette struct:

```rust
struct Palette {
    background: Color32,
    card: Color32,
    input: Color32,
    text_primary: Color32,
    text_secondary: Color32,
    text_muted: Color32,
    accent: Color32,
    accent_hover: Color32,
    success: Color32,
    danger: Color32,
    warning: Color32,
    focus_ring: Color32,
}
```

Dark/light variants paired so toggling causes no layout shifts (same spacing/sizing, different colors).

## Dashboard Composition

### Sidebar + Content

```rust
SidePanel::left("nav")
    .resizable(false)
    .default_width(200.0)
    .frame(Frame::new().fill(palette.card))
    .show(ctx, |ui| { /* nav items */ });

CentralPanel::default()
    .frame(Frame::new().fill(palette.background).inner_margin(24.0))
    .show(ctx, |ui| { /* cards grid */ });
```

### KPI Stat Row

Horizontal row of stat cards at the top of a dashboard. Each card: large number + label + optional trend/sparkline. Use egui-elegance `StatCard` or build with Frame + vertical layout.

## Component Library Selection

| Need | Pick |
|------|------|
| Just colors, keep custom widgets | catppuccin-egui or egui_colors |
| Full Style + spacing + typography | egui-aesthetix |
| Modern component library (cards, modals, drawers) | egui-elegance |
| Web-pattern port (shadcn/ui) with flexbox | egui-shadcn |
| Theme exploration/design | egui-themer |

## Anti-Patterns to Avoid

1. Global `set_visuals()` mid-frame — leaks in 0.34+; use `set_visuals_of()` at frame start
2. Default item_spacing everywhere — cramped and utilitarian
3. Cards without shadow or stroke — no visual separation from background
4. Monochrome hover/active states — use accent colors for feedback
5. Ignoring `interact_size` — tiny click targets feel broken on touch/high-DPI

## See Also

- [[egui-theming-and-style-system]] — API reference for Style/Visuals/Frame
- [[egui-custom-slider-rendering-and-layout]] — Custom widget painting
- [[egui-daemon-dashboard-architecture]] — ehash-forge dashboard structure
- [[tranche-configuration-ui-patterns]] — Tranche config UI in this project
