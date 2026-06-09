use eframe::egui;

use crate::app::EhashGui;
use crate::types::ServiceState;

impl EhashGui {
    pub fn render_bottom_panel(&self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("bottom_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let running_count = self
                    .service_states
                    .iter()
                    .filter(|((slot, _), state)| {
                        *slot == self.active_slot && matches!(state, ServiceState::Running)
                    })
                    .count();

                let total_count = self
                    .config
                    .slots
                    .get(self.active_slot)
                    .map(|s| s.services.len())
                    .unwrap_or(0);

                ui.label(format!("Services: {}/{} running", running_count, total_count));

                ui.separator();

                if let Some(ref err) = self.last_error {
                    ui.colored_label(egui::Color32::from_rgb(244, 67, 54), err);
                }
            });
        });
    }
}
