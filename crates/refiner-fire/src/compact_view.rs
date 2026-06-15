use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

use crate::colors::{lerp_color, tier_color};
use crate::types::*;

pub struct CompactView;

impl CompactView {
    pub fn show(ui: &mut egui::Ui, snapshot: &WalletSnapshot) {
        if snapshot.loading {
            ui.spinner();
            return;
        }

        ui.horizontal(|ui| {
            ui.strong(format!("{} ehash", snapshot.total_balance));
            ui.label(format!("({} keysets)", snapshot.keysets.len()));
        });

        ui.add_space(4.0);

        for keyset in &snapshot.keysets {
            Self::render_row(ui, keyset);
        }
    }

    fn render_row(ui: &mut egui::Ui, keyset: &KeysetState) {
        let palette = tier_color(keyset.tranche.tier);
        let freshness = keyset.freshness();
        let row_height = 28.0;

        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), row_height),
            egui::Sense::hover(),
        );
        let painter = ui.painter_at(rect);

        // Subtle background
        let bg = match keyset.phase {
            KeysetPhase::Active => Color32::from_rgba_premultiplied(40, 35, 30, 80),
            KeysetPhase::Melting => Color32::from_rgba_premultiplied(35, 30, 35, 80),
            KeysetPhase::Expired => Color32::from_rgba_premultiplied(25, 25, 25, 60),
        };
        painter.rect_filled(rect, 3.0, bg);

        // Tier color dot
        let dot_center = Pos2::new(rect.left() + 12.0, rect.center().y);
        let dot_color = lerp_color(palette.dim, palette.base, freshness);
        painter.circle_filled(dot_center, 5.0, dot_color);

        // Name
        let name = keyset.display_name();
        painter.text(
            Pos2::new(rect.left() + 24.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            &name,
            egui::FontId::proportional(12.0),
            lerp_color(
                Color32::from_rgb(100, 100, 100),
                Color32::from_rgb(210, 210, 210),
                freshness,
            ),
        );

        // Balance
        painter.text(
            Pos2::new(rect.right() - 100.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            format!("{}", keyset.balance),
            egui::FontId::proportional(12.0),
            Color32::from_rgb(180, 180, 180),
        );

        // Phase badge
        let (phase_text, phase_color) = match keyset.phase {
            KeysetPhase::Active => ("ACTIVE", Color32::from_rgb(80, 180, 80)),
            KeysetPhase::Melting => ("MELT", palette.base),
            KeysetPhase::Expired => ("EXPIRED", Color32::from_rgb(100, 100, 100)),
        };
        let badge_pos = Pos2::new(rect.right() - 12.0, rect.center().y);
        painter.text(
            badge_pos,
            egui::Align2::RIGHT_CENTER,
            phase_text,
            egui::FontId::proportional(10.0),
            phase_color,
        );

        // Freshness bar at bottom of row for melting keysets
        if keyset.phase == KeysetPhase::Melting {
            let bar_y = rect.bottom() - 3.0;
            let bar_rect = Rect::from_min_size(
                Pos2::new(rect.left() + 24.0, bar_y),
                Vec2::new(rect.width() - 130.0, 2.0),
            );
            painter.rect_filled(bar_rect, 1.0, Color32::from_rgb(35, 35, 35));
            let filled = Rect::from_min_size(
                bar_rect.min,
                Vec2::new(bar_rect.width() * freshness, 2.0),
            );
            let bar_color = if freshness < 0.2 {
                Color32::from_rgb(200, 70, 50)
            } else {
                dot_color
            };
            painter.rect_filled(filled, 1.0, bar_color);
        }
    }
}
