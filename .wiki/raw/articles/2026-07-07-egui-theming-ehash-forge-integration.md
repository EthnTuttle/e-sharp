---
title: "egui Theming Integration Guide for ehash-forge"
source: internal analysis
type: article
tags: [egui, theming, ehash-forge, integration, catppuccin, egui-elegance]
summary: "Hands-on integration guide for theming ehash-forge. Current state: 5 semantic color constants, no Visuals customization, eframe 0.31 (glow backend). Recommends catppuccin-egui for immediate palette + egui-aesthetix trait for brand evolution. Covers: dependency addition, theme initialization in ForgeApp::new, palette expansion, per-view card patterns, tab bar styling, and migration path to egui-elegance widgets."
quality: 4
retrieved: 2026-07-07
---

# egui Theming Integration Guide for ehash-forge

## Current State

**ehash-forge** (`crates/ehash-forge/`) uses eframe 0.31 with glow backend. The UI has:
- 9 tabs: Wallet, Mint, Send, Receive, Cashout, Tranches, Translator, Pair, Settings
- A `theme.rs` with 5 color constants (ERROR, ERROR_SOFT, SUCCESS, WARNING, MUTED) and a `copy_button` helper
- No Visuals customization — pure default egui dark theme
- Standard egui widgets: Grid, ComboBox, selectable_value tabs, Window for modals
- A busy spinner overlay and melting alert banner
- The Wallet tab uses `refiner-fire::ForgeView` (external widget crate)

## Recommended Approach: catppuccin-egui + Palette Expansion

### Step 1: Add Dependency

```toml
# crates/ehash-forge/Cargo.toml
[dependencies]
catppuccin-egui = { version = "5.7.0", default-features = false, features = ["egui31"] }
```

Note: check catppuccin-egui feature flags for the exact egui version gate. May need `egui28` or similar for eframe 0.31 (which bundles egui 0.31).

### Step 2: Initialize Theme in ForgeApp::new

```rust
// In ForgeApp::new, after creating the context:
pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
    // Apply theme immediately
    catppuccin_egui::set_theme(&cc.egui_ctx, catppuccin_egui::MOCHA);
    
    // Optionally customize spacing for more breathing room
    cc.egui_ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::Vec2::new(10.0, 6.0);
        style.spacing.button_padding = egui::Vec2::new(10.0, 5.0);
        style.spacing.window_margin = egui::Margin::same(12.0);
    });
    
    // ... rest of initialization
}
```

### Step 3: Expand theme.rs into a Palette

```rust
// ui/theme.rs
use eframe::egui::{self, Color32, Frame, Margin, Shadow, Stroke, Vec2};

// Semantic colors (keep existing, add new)
pub const ERROR: Color32 = Color32::from_rgb(220, 80, 80);
pub const ERROR_SOFT: Color32 = Color32::from_rgb(200, 100, 100);
pub const SUCCESS: Color32 = Color32::from_rgb(80, 200, 80);
pub const WARNING: Color32 = Color32::from_rgb(200, 180, 60);
pub const MUTED: Color32 = Color32::from_rgb(150, 150, 150);

// Card/surface colors (derived from catppuccin MOCHA)
pub const CARD_BG: Color32 = Color32::from_rgb(30, 30, 46);    // surface0
pub const CARD_BORDER: Color32 = Color32::from_rgb(69, 71, 90); // overlay0
pub const ACCENT: Color32 = Color32::from_rgb(137, 180, 250);   // blue

/// Standard card frame for content sections
pub fn card_frame() -> Frame {
    Frame::new()
        .fill(CARD_BG)
        .corner_radius(8.0)
        .inner_margin(Margin::same(12.0))
        .stroke(Stroke::new(1.0, CARD_BORDER))
        .shadow(Shadow {
            offset: Vec2::new(0.0, 2.0),
            blur: 6.0,
            spread: 0.0,
            color: Color32::from_black_alpha(30),
        })
}

/// Subtle card for less prominent sections
pub fn subtle_card_frame() -> Frame {
    Frame::new()
        .fill(CARD_BG)
        .corner_radius(6.0)
        .inner_margin(Margin::same(10.0))
}

pub fn copy_button(ui: &mut egui::Ui, text: &str) -> bool {
    let clicked = ui.small_button("copy").clicked();
    if clicked {
        ui.ctx().copy_text(text.to_string());
    }
    clicked
}
```

### Step 4: Apply Cards in Views

Example — wrap the quote table in mint_view.rs:

```rust
// Before:
egui::Grid::new("pending_quotes_grid")...

// After:
theme::card_frame().show(ui, |ui| {
    egui::Grid::new("pending_quotes_grid")
        .num_columns(4)
        .spacing([16.0, 4.0])
        .striped(true)
        .show(ui, |ui| { /* ... */ });
});
```

### Step 5: Style the Tab Bar

```rust
egui::TopBottomPanel::top("tab_bar")
    .frame(Frame::new()
        .fill(Color32::from_rgb(24, 24, 37))  // crust
        .inner_margin(Margin::symmetric(12.0, 6.0)))
    .show(ctx, |ui| {
        // tabs...
    });
```

## Alternative: egui-aesthetix for Custom Brand

If catppuccin's pastel palette doesn't fit the ehash brand, use egui-aesthetix to define a custom mining-themed palette:

```toml
egui-aesthetix = "0.2.4"
```

```rust
use egui_aesthetix::Aesthetix;

pub struct EhashTheme;
impl Aesthetix for EhashTheme {
    fn name(&self) -> &str { "ehash" }
    fn primary_accent_color_visuals(&self) -> Color32 { Color32::from_rgb(255, 165, 0) } // mining orange
    fn secondary_accent_color_visuals(&self) -> Color32 { Color32::from_rgb(0, 200, 100) } // success green
    fn bg_primary_color_visuals(&self) -> Color32 { Color32::from_rgb(20, 20, 30) }
    fn bg_secondary_color_visuals(&self) -> Color32 { Color32::from_rgb(15, 15, 25) }
    fn bg_triage_color_visuals(&self) -> Color32 { Color32::from_rgb(30, 30, 45) }
    fn bg_auxiliary_color_visuals(&self) -> Color32 { Color32::from_rgb(25, 25, 35) }
    fn bg_contrast_color_visuals(&self) -> Color32 { Color32::from_rgb(255, 165, 0) }
    fn fg_primary_text_color_visuals(&self) -> Option<Color32> { Some(Color32::from_rgb(220, 220, 230)) }
    fn fg_success_text_color_visuals(&self) -> Color32 { Color32::from_rgb(80, 200, 80) }
    fn fg_warn_text_color_visuals(&self) -> Color32 { Color32::from_rgb(200, 180, 60) }
    fn fg_error_text_color_visuals(&self) -> Color32 { Color32::from_rgb(220, 80, 80) }
    fn dark_mode_visuals(&self) -> bool { true }
    fn margin_style(&self) -> i8 { 10 }
    fn button_padding(&self) -> Vec2 { Vec2::new(10.0, 5.0) }
    fn item_spacing_style(&self) -> f32 { 10.0 }
    fn scroll_bar_width_style(&self) -> f32 { 10.0 }
    fn rounding_visuals(&self) -> u8 { 6 }
}

// Apply:
cc.egui_ctx.set_style(EhashTheme.custom_style());
```

## Migration Path to Component Libraries

If more visual polish is needed later:

1. **egui-elegance** is the better fit for ehash-forge because:
   - StatCard widget maps directly to balance/keyset displays
   - SegmentedControl for tab switching
   - Toast for operation feedback (replaces busy overlay)
   - Modal/Drawer for melt confirmation (replaces egui::Window)
   - ProgressRing for keyset expiry visualization

2. **egui-shadcn** is better if ehash-forge needs to match web UI patterns (e.g., if there's a companion web dashboard).

## Compatibility Notes

- eframe 0.31 = egui 0.31. Check crate feature flags match.
- catppuccin-egui version 5.x supports egui 0.26-0.33 via feature gates.
- egui-aesthetix 0.2.x targets egui 0.28+ (verify compatibility).
- egui-elegance/egui-shadcn may require newer egui — check before adopting.
- The glow backend supports all styling features. Shape::Callback for custom shaders uses `egui_glow::CallbackFn`.
- refiner-fire::ForgeView (wallet tab) renders independently — it inherits the global Visuals but may need its own color constants updated to match the new palette.
