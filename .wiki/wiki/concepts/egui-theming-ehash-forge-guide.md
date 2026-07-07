---
title: "egui Theming Integration for ehash-forge"
type: concept
tags: [egui, theming, ehash-forge, integration, catppuccin, egui-elegance, egui-shadcn]
created: 2026-07-07
updated: 2026-07-07
confidence: high
sources:
  - "[[2026-07-07-egui-theming-ehash-forge-integration]]"
  - "[[2026-07-07-egui-elegance-vs-shadcn-comparison]]"
summary: "Integration guide for theming ehash-forge. Current state: 5 color constants, no Visuals customization, eframe 0.31/glow. Recommendation: catppuccin-egui for immediate palette + card Frame helpers + egui-elegance for progressive widget replacement. Covers: dep setup, ForgeApp::new initialization, palette expansion, per-view card patterns, component library comparison for each forge widget need."
---

# egui Theming Integration for ehash-forge

## Current State

ehash-forge (`crates/ehash-forge/`) has:
- **eframe 0.31** (glow backend, egui 0.31)
- `ui/theme.rs`: 5 color constants (`ERROR`, `SUCCESS`, `WARNING`, `MUTED`, `ERROR_SOFT`) + `copy_button` helper
- No Visuals customization — pure default egui dark theme
- 9 tabs, standard egui widgets (Grid, ComboBox, selectable_value, Window for modals)
- Busy spinner overlay, melting alert banner, ForgeView from refiner-fire

## Recommended Path

### Phase 1: Immediate Theme (catppuccin-egui)

Zero widget changes. Just colors and spacing.

```toml
# Cargo.toml
catppuccin-egui = { version = "5.7.0", default-features = false, features = ["egui31"] }
```

```rust
// ForgeApp::new
catppuccin_egui::set_theme(&cc.egui_ctx, catppuccin_egui::MOCHA);
cc.egui_ctx.all_styles_mut(|style| {
    style.spacing.item_spacing = egui::Vec2::new(10.0, 6.0);
    style.spacing.button_padding = egui::Vec2::new(10.0, 5.0);
});
```

### Phase 2: Palette + Card Frames

Expand `theme.rs` with card helpers:

```rust
pub const CARD_BG: Color32 = Color32::from_rgb(30, 30, 46);    // catppuccin surface0
pub const CARD_BORDER: Color32 = Color32::from_rgb(69, 71, 90); // overlay0
pub const ACCENT: Color32 = Color32::from_rgb(137, 180, 250);   // blue

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(CARD_BG)
        .corner_radius(8.0)
        .inner_margin(Margin::same(12.0))
        .stroke(Stroke::new(1.0, CARD_BORDER))
        .shadow(Shadow { offset: Vec2::new(0.0, 2.0), blur: 6.0, spread: 0.0, color: Color32::from_black_alpha(30) })
}
```

Wrap existing view content in `theme::card_frame().show(ui, |ui| { ... })`.

### Phase 3: Component Library (egui-elegance)

For each ehash-forge widget need:

| Current Widget | Replace With | Why |
|---------------|-------------|-----|
| Balance heading | **StatCard** | Value + label + sparkline + trend |
| Keyset expiry | **ProgressRing** | Gauge zones for urgency |
| Tab bar (selectable_value) | **TabBar** | Focus-accent underlines |
| Melt confirmation (Window) | **Modal** | Proper overlay with backdrop |
| Alert banner | **Toast** | Timed, dismissible, queued |
| Connection dot | **Indicator** | Purpose-built status widget |
| Tier labels | **StatusPill** / **Badge** | Colored semantic labels |

### Alternative: Custom Brand Theme (egui-aesthetix)

If catppuccin's pastel doesn't fit the mining aesthetic:

```rust
pub struct EhashTheme;
impl Aesthetix for EhashTheme {
    fn primary_accent_color_visuals(&self) -> Color32 { Color32::from_rgb(255, 165, 0) } // mining orange
    fn bg_primary_color_visuals(&self) -> Color32 { Color32::from_rgb(20, 20, 30) }
    fn dark_mode_visuals(&self) -> bool { true }
    fn rounding_visuals(&self) -> u8 { 6 }
    // ... ~15 total methods
}
cc.egui_ctx.set_style(EhashTheme.custom_style());
```

## Component Library Selection

**egui-elegance wins** for ehash-forge because:
- StatCard/ProgressRing map directly to balance/expiry display
- Paired dark/light themes with zero layout shift
- Palette struct with 6 accent pairs → one per keyset tier
- Same architecture (leaf widgets, container widgets, overlays)
- No heavy deps (egui-shadcn needs egui_flex, 3.6MB WASM)

**egui-shadcn would win if**: companion web dashboard, flexbox layouts needed, or Table with built-in sort/pagination critical.

## Compatibility Notes

- eframe 0.31 = egui 0.31. Feature flags must match.
- catppuccin-egui 5.x supports egui 0.26-0.33 via feature gates.
- refiner-fire::ForgeView inherits global Visuals — update its internal color constants to match new palette.
- glow backend supports all styling features including Shape::Callback.

## Incremental Adoption

Each step is independently shippable:
1. catppuccin-egui + spacing tweaks (10 lines)
2. Card frames wrapping existing content
3. Tab bar replacement
4. Modal replacement for melt confirmation
5. StatCard/ProgressRing for wallet display
6. Toast system for alerts

## See Also

- [[egui-theming-and-style-system]] — Full API reference
- [[egui-modern-ui-design-patterns]] — Card/dashboard patterns
- [[egui-daemon-dashboard-architecture]] — Existing forge architecture
- [[egui-custom-slider-rendering-and-layout]] — Custom widget painting
