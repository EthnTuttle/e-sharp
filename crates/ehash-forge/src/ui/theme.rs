#![allow(dead_code)]

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Shadow, Stroke, Style, Visuals};
use eframe::egui::style::{Selection, WidgetVisuals, Widgets};
use eframe::egui::Vec2;

// ─── Surface Tokens ────────────────────────────────────────────────────────────
// Warm charcoal backgrounds — slight brown/amber undertone for forge aesthetic

pub const BG_BASE: Color32 = Color32::from_rgb(18, 15, 13);
pub const BG_PANEL: Color32 = Color32::from_rgb(24, 20, 17);
pub const BG_CARD: Color32 = Color32::from_rgb(32, 27, 22);
pub const BG_CARD_ELEVATED: Color32 = Color32::from_rgb(40, 34, 28);
pub const BG_INPUT: Color32 = Color32::from_rgb(26, 22, 18);
pub const BG_OVERLAY: Color32 = Color32::from_rgb(16, 13, 11);

// ─── Text Tokens ───────────────────────────────────────────────────────────────

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(225, 220, 215);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(180, 175, 168);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(120, 115, 110);
pub const TEXT_INVERSE: Color32 = Color32::from_rgb(18, 15, 13);

// ─── Border Tokens ─────────────────────────────────────────────────────────────

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(50, 44, 38);
pub const BORDER_DEFAULT: Color32 = Color32::from_rgb(65, 57, 48);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(90, 78, 65);
pub const BORDER_FOCUS: Color32 = Color32::from_rgb(205, 150, 50);

// ─── Semantic Tokens ───────────────────────────────────────────────────────────

pub const ERROR: Color32 = Color32::from_rgb(220, 80, 80);
pub const ERROR_SOFT: Color32 = Color32::from_rgb(200, 100, 100);
pub const SUCCESS: Color32 = Color32::from_rgb(80, 200, 80);
pub const WARNING: Color32 = Color32::from_rgb(200, 180, 60);
pub const INFO: Color32 = Color32::from_rgb(140, 170, 220);
pub const MUTED: Color32 = Color32::from_rgb(150, 150, 150);

// ─── Accent Tokens ─────────────────────────────────────────────────────────────
// Primary accent derived from Bronze tier — the quintessential forge color

pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(205, 150, 50);
pub const ACCENT_PRIMARY_HOVER: Color32 = Color32::from_rgb(225, 170, 60);
pub const ACCENT_SECONDARY: Color32 = Color32::from_rgb(160, 120, 80);

// ─── Spacing Scale ─────────────────────────────────────────────────────────────

pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;
pub const SPACE_XL: f32 = 24.0;

// ─── Corner Radius ─────────────────────────────────────────────────────────────

pub const RADIUS_SM: CornerRadius = CornerRadius::same(4);
pub const RADIUS_MD: CornerRadius = CornerRadius::same(6);
pub const RADIUS_LG: CornerRadius = CornerRadius::same(8);

// ─── Theme Installation ────────────────────────────────────────────────────────

pub fn install_theme(ctx: &egui::Context) {
    let mut style = Style::default();

    style.visuals = Visuals {
        dark_mode: true,
        override_text_color: None,
        panel_fill: BG_PANEL,
        window_fill: BG_CARD,
        window_stroke: Stroke::new(1.0, BORDER_DEFAULT),
        window_shadow: Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 2,
            color: Color32::from_black_alpha(80),
        },
        window_corner_radius: RADIUS_LG,
        window_highlight_topmost: true,
        menu_corner_radius: RADIUS_MD,
        faint_bg_color: BG_CARD,
        extreme_bg_color: BG_INPUT,
        code_bg_color: Color32::from_rgb(22, 18, 15),
        warn_fg_color: WARNING,
        error_fg_color: ERROR,
        hyperlink_color: ACCENT_PRIMARY,
        selection: Selection {
            bg_fill: Color32::from_rgba_premultiplied(205, 150, 50, 60),
            stroke: Stroke::new(1.0, ACCENT_PRIMARY),
        },
        widgets: Widgets {
            noninteractive: WidgetVisuals {
                bg_fill: BG_CARD,
                weak_bg_fill: BG_PANEL,
                bg_stroke: Stroke::new(0.5, BORDER_SUBTLE),
                corner_radius: RADIUS_SM,
                fg_stroke: Stroke::new(1.0, TEXT_SECONDARY),
                expansion: 0.0,
            },
            inactive: WidgetVisuals {
                bg_fill: Color32::from_rgb(38, 33, 27),
                weak_bg_fill: Color32::from_rgb(34, 29, 24),
                bg_stroke: Stroke::new(0.5, BORDER_SUBTLE),
                corner_radius: RADIUS_SM,
                fg_stroke: Stroke::new(1.0, TEXT_SECONDARY),
                expansion: 0.0,
            },
            hovered: WidgetVisuals {
                bg_fill: Color32::from_rgb(50, 43, 35),
                weak_bg_fill: Color32::from_rgb(46, 39, 32),
                bg_stroke: Stroke::new(1.0, BORDER_DEFAULT),
                corner_radius: RADIUS_SM,
                fg_stroke: Stroke::new(1.5, TEXT_PRIMARY),
                expansion: 1.0,
            },
            active: WidgetVisuals {
                bg_fill: Color32::from_rgb(60, 50, 40),
                weak_bg_fill: Color32::from_rgb(55, 46, 37),
                bg_stroke: Stroke::new(1.0, ACCENT_PRIMARY),
                corner_radius: RADIUS_SM,
                fg_stroke: Stroke::new(2.0, TEXT_PRIMARY),
                expansion: 1.0,
            },
            open: WidgetVisuals {
                bg_fill: Color32::from_rgb(45, 38, 30),
                weak_bg_fill: Color32::from_rgb(42, 36, 28),
                bg_stroke: Stroke::new(1.0, BORDER_DEFAULT),
                corner_radius: RADIUS_SM,
                fg_stroke: Stroke::new(1.0, TEXT_PRIMARY),
                expansion: 0.0,
            },
        },
        popup_shadow: Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 1,
            color: Color32::from_black_alpha(60),
        },
        indent_has_left_vline: true,
        striped: true,
        slider_trailing_fill: true,
        handle_shape: egui::style::HandleShape::Circle,
        interact_cursor: None,
        image_loading_spinners: true,
        numeric_color_space: egui::style::NumericColorSpace::GammaByte,
        ..Visuals::dark()
    };

    // Spacing — slightly more breathing room than egui defaults
    style.spacing.item_spacing = Vec2::new(SPACE_SM, SPACE_SM);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.button_padding = Vec2::new(SPACE_MD, SPACE_SM);
    style.spacing.indent = SPACE_XL;
    style.spacing.interact_size = Vec2::new(40.0, 22.0);
    style.spacing.combo_width = 160.0;

    ctx.set_style(style);
}

// ─── Frame Helpers ─────────────────────────────────────────────────────────────

pub fn card_frame() -> Frame {
    Frame {
        fill: BG_CARD,
        inner_margin: Margin::same(16),
        outer_margin: Margin::same(4),
        corner_radius: RADIUS_MD,
        stroke: Stroke::new(0.5, BORDER_SUBTLE),
        shadow: Shadow::NONE,
    }
}

pub fn elevated_card_frame() -> Frame {
    Frame {
        fill: BG_CARD_ELEVATED,
        inner_margin: Margin::same(16),
        outer_margin: Margin::same(4),
        corner_radius: RADIUS_MD,
        stroke: Stroke::new(1.0, BORDER_DEFAULT),
        shadow: Shadow {
            offset: [0, 2],
            blur: 6,
            spread: 0,
            color: Color32::from_black_alpha(40),
        },
    }
}

pub fn tab_bar_frame() -> Frame {
    Frame {
        fill: BG_BASE,
        inner_margin: Margin::symmetric(16, 8),
        outer_margin: Margin::ZERO,
        corner_radius: CornerRadius::ZERO,
        stroke: Stroke::new(0.5, BORDER_SUBTLE),
        shadow: Shadow::NONE,
    }
}

pub fn modal_frame() -> Frame {
    Frame {
        fill: BG_CARD_ELEVATED,
        inner_margin: Margin::same(24),
        outer_margin: Margin::same(8),
        corner_radius: RADIUS_LG,
        stroke: Stroke::new(1.0, BORDER_DEFAULT),
        shadow: Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 4,
            color: Color32::from_black_alpha(100),
        },
    }
}

// ─── Utilities ─────────────────────────────────────────────────────────────────

pub fn copy_button(ui: &mut egui::Ui, text: &str) -> bool {
    let clicked = ui.small_button("copy").clicked();
    if clicked {
        ui.ctx().copy_text(text.to_string());
    }
    clicked
}
