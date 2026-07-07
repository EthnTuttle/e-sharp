---
title: "egui Style/Visuals API Reference"
source: https://docs.rs/egui/0.31.1/egui/style/index.html
type: article
tags: [egui, style, visuals, theming, api-reference]
summary: "Complete reference for egui's styling system: Style (top-level), Visuals (appearance), Spacing (layout metrics), Widgets (5 interaction states × 6 properties), Selection, Shadow, Frame. Factory methods dark()/light(), ThemePreference API (0.31+), per-widget style overrides (0.34+), Classes system (0.35+)."
quality: 5
retrieved: 2026-07-07
---

# egui Style/Visuals API Reference

## Style Hierarchy

```rust
pub struct Style {
    pub override_text_style: Option<TextStyle>,
    pub override_font_id: Option<FontId>,
    pub text_styles: BTreeMap<TextStyle, FontId>,  // Small, Body, Monospace, Button, Heading
    pub spacing: Spacing,
    pub interaction: Interaction,
    pub visuals: Visuals,
    pub animation_time: f32,
    pub scroll_animation: ScrollAnimation,
}
```

## Visuals (Full Struct — egui 0.35)

```rust
pub struct Visuals {
    pub dark_mode: bool,
    pub text_options: TextOptions,
    pub override_text_color: Option<Color32>,
    pub weak_text_alpha: f32,
    pub weak_text_color: Option<Color32>,
    pub widgets: Widgets,
    pub selection: Selection,
    pub ime_composition: ImeComposition,
    pub hyperlink_color: Color32,
    pub faint_bg_color: Color32,
    pub extreme_bg_color: Color32,
    pub text_edit_bg_color: Option<Color32>,
    pub code_bg_color: Color32,
    pub warn_fg_color: Color32,
    pub error_fg_color: Color32,
    pub window_corner_radius: CornerRadius,
    pub window_shadow: Shadow,
    pub window_fill: Color32,
    pub window_stroke: Stroke,
    pub window_highlight_topmost: bool,
    pub menu_corner_radius: CornerRadius,
    pub panel_fill: Color32,
    pub popup_shadow: Shadow,
    pub resize_corner_size: f32,
    pub text_cursor: TextCursorStyle,
    pub clip_rect_margin: f32,
    pub button_frame: bool,
    pub collapsing_header_frame: bool,
    pub indent_has_left_vline: bool,
    pub striped: bool,
    pub slider_trailing_fill: bool,
    pub handle_shape: HandleShape,
    pub interact_cursor: Option<CursorIcon>,
    pub image_loading_spinners: bool,
    pub numeric_color_space: NumericColorSpace,
    pub disabled_alpha: f32,
}
```

## Widget Interaction States

```rust
pub struct Widgets {
    pub noninteractive: WidgetVisuals,
    pub inactive: WidgetVisuals,
    pub hovered: WidgetVisuals,
    pub active: WidgetVisuals,
    pub open: WidgetVisuals,
}

pub struct WidgetVisuals {
    pub bg_fill: Color32,
    pub weak_bg_fill: Color32,
    pub bg_stroke: Stroke,
    pub corner_radius: CornerRadius,
    pub fg_stroke: Stroke,
    pub expansion: f32,
}
```

### Default Dark Theme Widget Colors

| State | weak_bg_fill | fg_stroke | bg_stroke |
|-------|-------------|-----------|-----------|
| noninteractive | gray(27) | gray(140) | gray(60) |
| inactive | gray(60) | gray(180) | gray(60) |
| hovered | gray(70) | gray(240) | gray(150) |
| active | gray(55) | WHITE | WHITE |
| open | gray(45) | gray(210) | gray(60) |

Selection: `bg_fill: from_rgb(0, 92, 128)`, `stroke: from_rgb(192, 222, 255)`

## Spacing System

```rust
pub struct Spacing {
    pub item_spacing: Vec2,          // gap between consecutive widgets
    pub window_margin: Margin,       // window inner padding
    pub menu_margin: Margin,         // menu panel padding
    pub button_padding: Vec2,        // extra space around button text
    pub indent: f32,                 // collapsing region indent
    pub interact_size: Vec2,         // minimum clickable area (y = button height)
    pub slider_width: f32,
    pub slider_rail_height: f32,
    pub combo_width: f32,
    pub combo_height: f32,
    pub text_edit_width: f32,
    pub icon_width: f32,
    pub icon_width_inner: f32,
    pub icon_spacing: f32,
    pub default_area_size: Vec2,
    pub tooltip_width: f32,
    pub menu_width: f32,
    pub menu_spacing: f32,
    pub scroll: ScrollStyle,
}
```

## Theme Switching API (egui 0.31+)

```rust
// Theme preference (Dark/Light/System)
ctx.set_theme(ThemePreference::Dark);
ctx.set_theme(ThemePreference::System);  // follow OS

// Direct visuals
ctx.set_visuals(Visuals::dark());
ctx.set_visuals_of(Theme::Dark, my_visuals);

// Style-level modification
ctx.all_styles_mut(|style| { /* modify both themes */ });
ctx.style_mut_of(Theme::Dark, |style| { style.visuals.panel_fill = Color32::BLACK; });

// Built-in radio button widget
let mut pref = ThemePreference::System;
pref.radio_buttons(ui);
```

## Frame Container API

```rust
pub struct Frame {
    pub inner_margin: Margin,       // CSS padding equivalent
    pub fill: Color32,              // background
    pub stroke: Stroke,             // border
    pub corner_radius: CornerRadius,// rounding
    pub outer_margin: Margin,       // CSS margin equivalent
    pub shadow: Shadow,             // drop shadow
}
```

Four nested rectangles: content_rect → fill_rect → widget_rect → outer_rect

### Frame Presets

- `Frame::group()` — bordered section
- `Frame::window()` — floating window style
- `Frame::popup()` — dropdown/tooltip container
- `Frame::menu()` — menu panel
- `Frame::canvas()` / `Frame::dark_canvas()` — drawing areas

### Dynamic Styling (Two-Phase)

```rust
let frame = Frame::group(ui.style());
let mut prepared = frame.begin(ui);
let response = prepared.content_ui.label("Hover me");
if response.hovered() {
    prepared.frame.fill = Color32::LIGHT_BLUE;
}
prepared.paint(ui);
```

## Shadow (CSS-like, since 0.30)

```rust
pub struct Shadow {
    pub offset: Vec2,   // direction of shadow
    pub blur: f32,      // gaussian blur radius
    pub spread: f32,    // expansion before blur
    pub color: Color32, // shadow color with alpha
}
```

## Classes System (egui 0.35+)

```rust
// Add classes to container:
ui.scope_builder(UiBuilder::new().with_class("my_container"), |ui| {
    // widgets inside
});

// Query classes in widget:
let in_container = ui.stack().iter().any(|s| s.classes.has("my_container"));
```

## Per-Widget Style (egui 0.34+)

Individual widget instances can have distinct visual treatments without global style mutations. Example: custom fill colors per tranche segment on sliders.
