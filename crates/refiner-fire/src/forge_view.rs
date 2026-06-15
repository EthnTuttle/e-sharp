use eframe::egui::{self, Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};

use crate::colors::{lerp_color, tier_color};
use crate::types::*;

pub struct ForgeView {
    pub melt_dialog: MeltDialog,
    events: Vec<ForgeEvent>,
}

impl ForgeView {
    pub fn new() -> Self {
        Self {
            melt_dialog: MeltDialog::default(),
            events: Vec::new(),
        }
    }

    /// Render the forge view into the given Ui. Returns any events emitted this frame.
    pub fn show(&mut self, ui: &mut egui::Ui, snapshot: &WalletSnapshot) -> Vec<ForgeEvent> {
        self.events.clear();

        if snapshot.loading {
            self.render_loading(ui);
            return std::mem::take(&mut self.events);
        }

        self.render_header(ui, snapshot);
        ui.add_space(12.0);

        // Active keyset — the furnace
        let active: Vec<_> = snapshot
            .keysets
            .iter()
            .filter(|k| k.phase == KeysetPhase::Active)
            .collect();
        if !active.is_empty() {
            ui.heading("The Furnace");
            ui.label("Active shares being refined into ehash");
            ui.add_space(8.0);
            for keyset in &active {
                self.render_active_keyset(ui, keyset);
                ui.add_space(6.0);
            }
        }

        // Melting keysets — cooling ingots
        let melting: Vec<_> = snapshot
            .keysets
            .iter()
            .filter(|k| k.phase == KeysetPhase::Melting)
            .collect();
        if !melting.is_empty() {
            ui.add_space(12.0);
            ui.heading("Ready to Forge");
            ui.label("Refined ehash — redeem via Lightning");
            ui.add_space(8.0);
            for keyset in &melting {
                self.render_melting_keyset(ui, keyset);
                ui.add_space(6.0);
            }
        }

        // Expired keysets
        let expired: Vec<_> = snapshot
            .keysets
            .iter()
            .filter(|k| k.phase == KeysetPhase::Expired)
            .collect();
        if !expired.is_empty() {
            ui.add_space(12.0);
            ui.heading("Ashes");
            ui.label("Expired — the season has passed");
            ui.add_space(4.0);
            for keyset in &expired {
                self.render_expired_keyset(ui, keyset);
            }
        }

        // Melt dialog
        if self.melt_dialog.open {
            self.render_melt_dialog(ui);
        }

        std::mem::take(&mut self.events)
    }

    fn render_loading(&self, ui: &mut egui::Ui) {
        ui.centered_and_justified(|ui| {
            ui.spinner();
        });
    }

    fn render_header(&mut self, ui: &mut egui::Ui, snapshot: &WalletSnapshot) {
        ui.horizontal(|ui| {
            ui.heading(format!("{} ehash", snapshot.total_balance));
            if let Some(prev) = snapshot.previous_balance {
                if snapshot.total_balance > prev {
                    let delta = snapshot.total_balance - prev;
                    ui.colored_label(Color32::from_rgb(100, 220, 100), format!("+{}", delta));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Refresh").clicked() {
                    self.events.push(ForgeEvent::RefreshRequested);
                }
            });
        });
    }

    fn render_active_keyset(&self, ui: &mut egui::Ui, keyset: &KeysetState) {
        let palette = tier_color(keyset.tranche.tier);
        let freshness = keyset.freshness();

        let (rect, _response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 72.0), egui::Sense::hover());
        let painter = ui.painter_at(rect);

        // Background with warm glow
        let bg_color = lerp_color(Color32::from_rgb(30, 20, 15), palette.dim, 0.3);
        painter.rect_filled(rect, 6.0, bg_color);

        // Pulsing glow border to indicate active furnace
        let glow_alpha = (freshness * 180.0) as u8 + 40;
        let border_color = Color32::from_rgba_premultiplied(
            palette.glow.r(),
            palette.glow.g(),
            palette.glow.b(),
            glow_alpha,
        );
        painter.rect_stroke(rect, 6.0, Stroke::new(2.0, border_color), StrokeKind::Outside);

        // Tier icon (circle with tier color)
        let icon_center = Pos2::new(rect.left() + 28.0, rect.center().y);
        painter.circle_filled(icon_center, 16.0, palette.base);
        painter.circle_stroke(icon_center, 16.0, Stroke::new(1.5, palette.glow));

        // Inner glow dot
        painter.circle_filled(icon_center, 6.0, palette.glow);

        // Text
        let text_x = rect.left() + 56.0;
        let name = keyset.display_name();
        painter.text(
            Pos2::new(text_x, rect.top() + 16.0),
            egui::Align2::LEFT_TOP,
            &name,
            egui::FontId::proportional(16.0),
            palette.base,
        );
        painter.text(
            Pos2::new(text_x, rect.top() + 36.0),
            egui::Align2::LEFT_TOP,
            format!("{} ehash", keyset.balance),
            egui::FontId::proportional(13.0),
            Color32::from_rgb(200, 200, 200),
        );
        painter.text(
            Pos2::new(text_x, rect.top() + 54.0),
            egui::Align2::LEFT_TOP,
            format!(
                "{}x · 2^{}-2^{}",
                keyset.tranche.payout_multiplier,
                keyset.tranche.difficulty_min,
                keyset.tranche.difficulty_max
            ),
            egui::FontId::proportional(11.0),
            Color32::from_rgb(150, 150, 150),
        );

        // Balance display on right
        painter.text(
            Pos2::new(rect.right() - 16.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            format!("{}", keyset.balance),
            egui::FontId::proportional(20.0),
            palette.glow,
        );
    }

    fn render_melting_keyset(&mut self, ui: &mut egui::Ui, keyset: &KeysetState) {
        let palette = tier_color(keyset.tranche.tier);
        let freshness = keyset.freshness();

        let desired_width = ui.available_width();
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(desired_width, 80.0), egui::Sense::click());
        let painter = ui.painter_at(rect);

        // Background dims toward expiry
        let bg = lerp_color(
            Color32::from_rgb(20, 18, 22),
            Color32::from_rgb(40, 30, 25),
            freshness,
        );
        painter.rect_filled(rect, 6.0, bg);

        // Border glow dims with freshness
        let border_alpha = (freshness * 160.0) as u8 + 30;
        let border_color = Color32::from_rgba_premultiplied(
            palette.base.r(),
            palette.base.g(),
            palette.base.b(),
            border_alpha,
        );
        painter.rect_stroke(
            rect,
            6.0,
            Stroke::new(1.5, border_color),
            StrokeKind::Outside,
        );

        // Ingot shape (rounded rect as trophy icon)
        let ingot_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 28.0, rect.center().y),
            Vec2::new(24.0, 16.0),
        );
        let ingot_color = lerp_color(palette.dim, palette.base, freshness);
        painter.rect_filled(ingot_rect, 3.0, ingot_color);

        // Text
        let text_x = rect.left() + 56.0;
        let name = keyset.display_name();
        painter.text(
            Pos2::new(text_x, rect.top() + 14.0),
            egui::Align2::LEFT_TOP,
            &name,
            egui::FontId::proportional(15.0),
            lerp_color(palette.dim, palette.base, freshness),
        );
        painter.text(
            Pos2::new(text_x, rect.top() + 34.0),
            egui::Align2::LEFT_TOP,
            format!("{} ehash available", keyset.balance),
            egui::FontId::proportional(13.0),
            Color32::from_rgb(190, 190, 190),
        );

        // Expiry countdown
        let expiry_text = format_duration(keyset.secs_until_expiry);
        let expiry_color = if freshness < 0.2 {
            Color32::from_rgb(220, 80, 60)
        } else {
            Color32::from_rgb(160, 160, 160)
        };
        painter.text(
            Pos2::new(text_x, rect.top() + 52.0),
            egui::Align2::LEFT_TOP,
            format!("Expires in {}", expiry_text),
            egui::FontId::proportional(11.0),
            expiry_color,
        );

        // Freshness bar
        let bar_rect = Rect::from_min_size(
            Pos2::new(text_x, rect.top() + 68.0),
            Vec2::new((desired_width - 80.0) * 0.5, 4.0),
        );
        painter.rect_filled(bar_rect, 2.0, Color32::from_rgb(40, 40, 40));
        let filled_rect = Rect::from_min_size(
            bar_rect.min,
            Vec2::new(bar_rect.width() * freshness, 4.0),
        );
        painter.rect_filled(filled_rect, 2.0, ingot_color);

        // Melt button on right
        let button_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 50.0, rect.center().y),
            Vec2::new(72.0, 28.0),
        );
        let button_hovered = response.hovered()
            && ui.input(|i| {
                i.pointer
                    .hover_pos()
                    .is_some_and(|p| button_rect.contains(p))
            });
        let button_bg = if button_hovered {
            Color32::from_rgb(80, 60, 30)
        } else {
            Color32::from_rgb(50, 40, 25)
        };
        painter.rect_filled(button_rect, 4.0, button_bg);
        painter.rect_stroke(
            button_rect,
            4.0,
            Stroke::new(1.0, palette.base),
            StrokeKind::Outside,
        );
        painter.text(
            button_rect.center(),
            egui::Align2::CENTER_CENTER,
            "Forge \u{26A1}",
            egui::FontId::proportional(12.0),
            palette.base,
        );

        if response.clicked() {
            if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                if button_rect.contains(pos) {
                    self.melt_dialog.keyset_id = Some(keyset.keyset_id.clone());
                    self.melt_dialog.amount_str = format!("{}", keyset.balance);
                    self.melt_dialog.invoice.clear();
                    self.melt_dialog.open = true;
                }
            }
        }
    }

    fn render_expired_keyset(&self, ui: &mut egui::Ui, keyset: &KeysetState) {
        let palette = tier_color(keyset.tranche.tier);

        ui.horizontal(|ui| {
            let (icon_rect, _) =
                ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(icon_rect, 2.0, palette.dim);

            ui.colored_label(
                Color32::from_rgb(100, 100, 100),
                format!(
                    "{} — {} ehash (expired)",
                    keyset.display_name(),
                    keyset.balance
                ),
            );
        });
    }

    fn render_melt_dialog(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.heading("Forge Lightning \u{26A1}");

        if let Some(ref kid) = self.melt_dialog.keyset_id.clone() {
            ui.label(format!("From: {}", kid));

            ui.horizontal(|ui| {
                ui.label("Amount:");
                ui.text_edit_singleline(&mut self.melt_dialog.amount_str);
            });

            ui.horizontal(|ui| {
                ui.label("BOLT11 Invoice:");
                ui.text_edit_singleline(&mut self.melt_dialog.invoice);
            });

            ui.horizontal(|ui| {
                let amount_valid = self
                    .melt_dialog
                    .amount_str
                    .parse::<u64>()
                    .ok()
                    .filter(|&a| a > 0);
                let can_melt =
                    amount_valid.is_some() && !self.melt_dialog.invoice.trim().is_empty();

                ui.add_enabled_ui(can_melt, |ui| {
                    if ui.button("Execute Melt").clicked() {
                        if let Some(amount) = amount_valid {
                            self.events.push(ForgeEvent::MeltRequested {
                                keyset_id: kid.clone(),
                                amount,
                                invoice: self.melt_dialog.invoice.trim().to_string(),
                            });
                            self.melt_dialog.open = false;
                        }
                    }
                });

                if ui.button("Cancel").clicked() {
                    self.melt_dialog.open = false;
                }
            });
        }
    }
}

fn format_duration(secs: u64) -> String {
    if secs == 0 {
        return "expired".to_string();
    }
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    if hours > 0 {
        format!("{}h {}m", hours, minutes)
    } else {
        format!("{}m", minutes)
    }
}
