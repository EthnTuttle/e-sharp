use std::time::Duration;

use eframe::egui;

use crate::app::EhashGui;
use crate::types::ServiceState;
use crate::ui::alerts::AlertLevel;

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

                let dot_color = if running_count == total_count && total_count > 0 {
                    egui::Color32::from_rgb(76, 175, 80)
                } else if running_count > 0 {
                    egui::Color32::from_rgb(255, 193, 7)
                } else {
                    egui::Color32::from_rgb(158, 158, 158)
                };
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(8.0, 8.0),
                    egui::Sense::hover(),
                );
                ui.painter()
                    .circle_filled(rect.center(), 4.0, dot_color);

                ui.label(format!("Stack: {}/{}", running_count, total_count));
                ui.separator();

                let mint_connected = self.wallet_state.tranche_config.is_some();
                if mint_connected {
                    ui.label("Mint: connected");
                } else {
                    ui.colored_label(
                        egui::Color32::from_rgb(158, 158, 158),
                        "Mint: \u{2014}",
                    );
                }

                ui.separator();

                if self.wallet_state.total_balance > 0 {
                    ui.label(format!("Balance: {} ehash", self.wallet_state.total_balance));
                }

                // Alert / error display (right-aligned)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(ref err) = self.last_error {
                        ui.colored_label(egui::Color32::from_rgb(244, 67, 54), err);
                    } else if let Some(alert) = self.alerts.most_critical_within(Duration::from_secs(60)) {
                        let color = match alert.level {
                            AlertLevel::Critical => egui::Color32::from_rgb(244, 67, 54),
                            AlertLevel::Warning => egui::Color32::from_rgb(255, 193, 7),
                            AlertLevel::Info => egui::Color32::from_rgb(158, 158, 158),
                        };
                        ui.colored_label(color, &alert.message);
                    }
                });
            });
        });
    }
}
