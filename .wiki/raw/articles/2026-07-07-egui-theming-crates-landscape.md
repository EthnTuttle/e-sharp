---
title: "egui Theming Crates Landscape"
source: https://github.com/catppuccin/egui
type: article
tags: [egui, theming, catppuccin, egui-aesthetix, egui-colors, egui-elegance, egui-shadcn, crates]
summary: "Survey of egui theming crates: catppuccin-egui (palette mapping, 342 stars), egui-aesthetix (trait-based theme architecture), egui_colors (Radix 12-step + APCA accessibility), egui-elegance (50+ modern widgets, 4 themes), egui-shadcn (shadcn/ui port, 60+ components, flexbox), egui-themer (visual editor), egui-theme-lerp (animated transitions)."
quality: 5
retrieved: 2026-07-07
---

# egui Theming Crates Landscape

## catppuccin-egui (Most Popular)

- **GitHub**: https://github.com/catppuccin/egui (342 stars)
- **Version**: 5.7.0 (June 2026)
- **Approach**: Palette mapping — one-liner application

```toml
catppuccin-egui = { version = "5.7.0", default-features = false, features = ["egui33"] }
```

```rust
catppuccin_egui::set_theme(&ctx, catppuccin_egui::MOCHA);
```

Four palettes: LATTE (light), FRAPPE, MACCHIATO, MOCHA (dark)

### Implementation Pattern

```rust
pub fn set_theme(ctx: &egui::Context, theme: Theme) {
    let old = ctx.style().visuals.clone();
    ctx.set_visuals(theme.visuals(old));
}

fn make_widget_visual(old: WidgetVisuals, theme: &Theme, bg_fill: Color32) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill,
        weak_bg_fill: bg_fill,
        bg_stroke: Stroke { color: theme.overlay1, ..old.bg_stroke },
        fg_stroke: Stroke { color: theme.text, ..old.fg_stroke },
        ..old
    }
}

impl Theme {
    fn visuals(&self, old: Visuals) -> Visuals {
        let is_latte = *self == LATTE;
        let shadow_color = if is_latte {
            Color32::from_black_alpha(25)
        } else {
            Color32::from_black_alpha(96)
        };
        Visuals {
            hyperlink_color: self.rosewater,
            faint_bg_color: self.surface0,
            extreme_bg_color: self.crust,
            code_bg_color: self.mantle,
            warn_fg_color: self.peach,
            error_fg_color: self.maroon,
            window_fill: self.base,
            panel_fill: self.base,
            window_stroke: Stroke { color: self.overlay1, ..old.window_stroke },
            widgets: Widgets {
                noninteractive: make_widget_visual(old.widgets.noninteractive, self, self.base),
                inactive: make_widget_visual(old.widgets.inactive, self, self.surface0),
                hovered: make_widget_visual(old.widgets.hovered, self, self.surface2),
                active: make_widget_visual(old.widgets.active, self, self.surface1),
                open: make_widget_visual(old.widgets.open, self, self.surface0),
            },
            selection: Selection {
                bg_fill: self.blue.linear_multiply(if is_latte { 0.4 } else { 0.2 }),
                stroke: Stroke { color: self.text, ..old.selection.stroke },
            },
            window_shadow: Shadow { color: shadow_color, ..old.window_shadow },
            popup_shadow: Shadow { color: shadow_color, ..old.popup_shadow },
            dark_mode: !is_latte,
            ..old
        }
    }
}
```

## egui-aesthetix (Trait-Based Architecture)

- **GitHub**: https://github.com/thebashpotato/egui-aesthetix
- **Version**: 0.2.4
- **Approach**: Define ~15 semantic color/spacing methods, get a complete Style

Ships 5 themes: Standard (Adwaita), Carl (KDE Plasma), Nord, Tokyo Night (dark/light for each).

```rust
pub trait Aesthetix {
    fn name(&self) -> &str;
    fn primary_accent_color_visuals(&self) -> Color32;
    fn secondary_accent_color_visuals(&self) -> Color32;
    fn bg_primary_color_visuals(&self) -> Color32;    // panel_fill, window_fill
    fn bg_secondary_color_visuals(&self) -> Color32;  // faint_bg_color
    fn bg_triage_color_visuals(&self) -> Color32;     // extreme_bg_color
    fn bg_auxiliary_color_visuals(&self) -> Color32;   // code_bg_color
    fn bg_contrast_color_visuals(&self) -> Color32;    // hyperlink_color
    fn fg_primary_text_color_visuals(&self) -> Option<Color32>;
    fn fg_success_text_color_visuals(&self) -> Color32;
    fn fg_warn_text_color_visuals(&self) -> Color32;
    fn fg_error_text_color_visuals(&self) -> Color32;
    fn dark_mode_visuals(&self) -> bool;
    fn margin_style(&self) -> i8;
    fn button_padding(&self) -> Vec2;
    fn item_spacing_style(&self) -> f32;
    fn scroll_bar_width_style(&self) -> f32;
    fn rounding_visuals(&self) -> u8;
    // Default impls build full Style from above
    fn custom_style(&self) -> Style { /* ... */ }
}
```

### Example: Tokyo Night Theme

```rust
impl Aesthetix for TokyoNight {
    fn name(&self) -> &'static str { "Tokyo Night" }
    fn primary_accent_color_visuals(&self) -> Color32 { Color32::from_rgb(113, 189, 251) }
    fn secondary_accent_color_visuals(&self) -> Color32 { Color32::from_rgb(215, 135, 255) }
    fn bg_primary_color_visuals(&self) -> Color32 { Color32::from_rgb(34, 35, 39) }
    fn bg_secondary_color_visuals(&self) -> Color32 { Color32::from_rgb(28, 29, 33) }
    fn bg_triage_color_visuals(&self) -> Color32 { Color32::from_rgb(41, 42, 46) }
    fn bg_auxiliary_color_visuals(&self) -> Color32 { Color32::from_rgb(31, 32, 36) }
    fn bg_contrast_color_visuals(&self) -> Color32 { Color32::from_rgb(49, 50, 54) }
    fn fg_primary_text_color_visuals(&self) -> Option<Color32> { Some(Color32::from_rgb(196, 200, 213)) }
    fn fg_success_text_color_visuals(&self) -> Color32 { Color32::from_rgb(80, 250, 123) }
    fn fg_warn_text_color_visuals(&self) -> Color32 { Color32::from_rgb(255, 215, 64) }
    fn fg_error_text_color_visuals(&self) -> Color32 { Color32::from_rgb(229, 46, 47) }
    fn dark_mode_visuals(&self) -> bool { true }
    fn margin_style(&self) -> i8 { 12 }
    fn button_padding(&self) -> Vec2 { Vec2 { x: 12.0, y: 10.0 } }
    fn item_spacing_style(&self) -> f32 { 18.0 }
    fn scroll_bar_width_style(&self) -> f32 { 14.0 }
    fn rounding_visuals(&self) -> u8 { 6 }
}
```

## egui_colors (Radix + APCA Accessibility)

- **GitHub**: https://github.com/frankvgompel/egui_colors
- **Approach**: Algorithmic palette generation from single base color using Radix 12-step scale + APCA contrast

### 12-Step Token → egui Mapping

| Index | Semantic Token | egui Target |
|-------|---------------|-------------|
| 0 | app_background | extreme_bg_color, faint_bg_color |
| 1 | subtle_background | window_fill, panel_fill |
| 2 | ui_element_background | widgets.inactive.weak_bg_fill, code_bg_color |
| 3 | hovered_ui_element_background | widgets.hovered.weak_bg_fill |
| 4 | active_ui_element_background | widgets.active/open.weak_bg_fill |
| 5 | subtle_borders | widgets.noninteractive.bg_stroke.color |
| 6 | ui_element_border_focus | widgets.active/open.bg_stroke.color |
| 7 | hovered_ui_element_border | widgets.hovered.bg_stroke.color |
| 8 | solid_backgrounds | selection.bg_fill |
| 9 | hovered_solid_backgrounds | hyperlink_color |
| 10 | low_contrast_text | text_cursor, widgets.inactive.fg_stroke |
| 11 | high_contrast_text | widgets.hovered/active.fg_stroke |

Scale generation: OkHsl color space, separate light/dark algorithms, APCA contrast thresholds (-46 for light, -95.4 for dark) trigger automatic adjustments.

```rust
let theme = [ThemeColor::Custom([r, g, b]); 12];
let colorix = Colorix::global(ctx, theme);
```

## egui-elegance (Modern Component Library)

- **GitHub**: https://github.com/stephenberry/egui-elegance
- **Approach**: 50+ modern widgets with 4 built-in themes

### Theme System

```rust
Theme::slate().install(ui.ctx());  // one-line application
```

4 themes: Slate (dark), Charcoal (dark), Frost (light), Paper (light) — paired so toggling causes no layout shifts.

Palette struct: surface colors (background, card, input), text at 3 hierarchy levels, 6 accent pairs with hover variants, focus/success/danger/warning accents.

### Card Pattern

```rust
Card::new()
    .heading("Dashboard")
    .padding(16.0)
    .fill(theme.palette.card)
    .corner_radius(8.0)
    .bordered(true)
    .show(ui, |ui| { /* content */ });
```

### Widget Categories (50+)

- **Inputs**: TextInput, TextArea, TagInput, Select, RemovableChip
- **Toggles**: Checkbox, Switch, SegmentedButton, SegmentedControl
- **Navigation**: TabBar, BrowserTabs, Menu, ContextMenu, MenuBar
- **Feedback**: Button (6 colors × 3 sizes), StatusPill, Spinner, ProgressBar/Ring, Toast
- **Layout**: Modal, Drawer, Popover, Accordion, SortableList (drag-drop)
- **Data**: Avatar/AvatarGroup, StatCard (KPI with sparklines), Steps, RadialGauge

## egui-shadcn (Web Design System Port)

- **GitHub**: https://github.com/pjankiewicz/egui-shadcn
- **Approach**: Port of shadcn/ui (web) to egui with 60+ components + egui_flex for flexbox

```rust
egui_shadcn::setup_fonts(&cc.egui_ctx);
let theme = egui_shadcn::theme::shadcn_theme_light::light();
egui_shadcn::ShadcnThemeExt::set_shadcn_theme(&cc.egui_ctx, theme);
```

60+ components: Button, Card, Tabs, Dialog, Drawer, Toast, Table, Carousel, etc.
Uses `egui_flex` for gap/grow/wrap-based dashboard layouts.

## egui-themer (Visual Theme Editor)

- **GitHub**: https://github.com/grantshandy/egui-themer (89 stars)
- **Live**: https://grantshandy.github.io/egui-themer/
- **Approach**: WYSIWYG editor, exports JSON or Rust source

```rust
// JSON export (egui::Style implements Serialize)
serde_json::to_string_pretty(&style)

// JSON import
let style: Style = serde_json::from_str(&json_string)?;
ctx.set_style(Arc::new(style));
```

## egui-theme-lerp (Animated Transitions)

- **GitHub**: https://github.com/TheRustyPickle/egui-theme-lerp

```rust
use egui_theme_lerp::ThemeAnimator;

let theme_animator = ThemeAnimator::new(Visuals::light(), Visuals::dark());
// In update loop:
theme_animator.animate(ctx);
// On button click:
theme_animator.start();
```

Smooth per-frame interpolation between any two Visuals objects using egui's built-in animation system.
