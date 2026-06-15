use eframe::egui;

use crate::app::{ActiveView, EhashGui};

impl EhashGui {
    pub fn render_top_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Hashboard");
                ui.separator();

                if ui
                    .selectable_label(matches!(self.active_view, ActiveView::Forge), "Forge")
                    .clicked()
                {
                    self.active_view = ActiveView::Forge;
                }

                if ui
                    .selectable_label(matches!(self.active_view, ActiveView::Daemons), "Daemons")
                    .clicked()
                {
                    self.active_view = ActiveView::Daemons;
                }

                if ui
                    .selectable_label(matches!(self.active_view, ActiveView::Wallet), "Wallet")
                    .clicked()
                {
                    self.active_view = ActiveView::Wallet;
                }

                ui.separator();

                // Slot tabs
                for slot_idx in 0..self.num_slots {
                    let slot_name = self
                        .config
                        .slots
                        .get(slot_idx)
                        .map(|s| s.name.as_str())
                        .unwrap_or("Slot");
                    let label = if self.num_slots > 1 {
                        format!("{}", slot_name)
                    } else {
                        slot_name.to_string()
                    };
                    if ui
                        .selectable_label(self.active_slot == slot_idx, &label)
                        .clicked()
                    {
                        self.active_slot = slot_idx;
                    }
                }

                // Right-aligned config button
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .selectable_label(self.show_slot_config, "\u{2699} Config")
                        .clicked()
                    {
                        self.show_slot_config = !self.show_slot_config;
                    }
                });
            });
        });
    }
}
