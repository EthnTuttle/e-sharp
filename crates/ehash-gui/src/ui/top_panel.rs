use eframe::egui;

use crate::app::{ActiveView, EhashGui};

impl EhashGui {
    pub fn render_top_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Hashboard");
                ui.separator();

                if ui
                    .selectable_label(matches!(self.active_view, ActiveView::Stack), "Stack")
                    .clicked()
                {
                    self.active_view = ActiveView::Stack;
                }

                if ui
                    .selectable_label(matches!(self.active_view, ActiveView::Mining), "Mining")
                    .clicked()
                {
                    self.active_view = ActiveView::Mining;
                }

                if ui
                    .selectable_label(matches!(self.active_view, ActiveView::Forge), "Forge")
                    .clicked()
                {
                    self.active_view = ActiveView::Forge;
                }

                // Right-aligned config button
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .selectable_label(self.show_config, "\u{2699} Config")
                        .clicked()
                    {
                        self.show_config = !self.show_config;
                    }
                });
            });
        });
    }
}
