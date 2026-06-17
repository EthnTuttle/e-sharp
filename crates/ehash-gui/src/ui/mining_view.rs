use eframe::egui;

use crate::app::EhashGui;
use crate::channels::Command;
use crate::types::{ServiceId, ServiceState};
use crate::ui::daemon_hud::DaemonMetrics;

impl EhashGui {
    pub fn render_mining_view(&mut self, ui: &mut egui::Ui) {
        let translator_metrics =
            DaemonMetrics::parse_from_logs(ServiceId::Translator, &self.log_buffer);
        let iroh_metrics =
            DaemonMetrics::parse_from_logs(ServiceId::IrohTunnel, &self.log_buffer);

        let any_running = [ServiceId::IrohTunnel, ServiceId::Translator]
            .iter()
            .any(|svc| {
                self.service_states
                    .get(svc)
                    .map(|s| s.is_running())
                    .unwrap_or(false)
            });

        egui::ScrollArea::vertical().show(ui, |ui| {
            // --- Share counters ---
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .inner_margin(12.0)
                .corner_radius(6.0)
                .show(ui, |ui| {
                    ui.strong("Shares");
                    ui.add_space(4.0);
                    let accepted = translator_metrics
                        .shares_accepted
                        .map(|n| format!("{}", n))
                        .unwrap_or_else(|| "--".to_string());
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(80, 200, 120),
                            format!("Accepted: {}", accepted),
                        );
                    });
                    if let Some(miners) = translator_metrics.connected_miners {
                        ui.label(
                            egui::RichText::new(format!("Downstream miners: {}", miners))
                                .small()
                                .weak(),
                        );
                    }
                });

            ui.add_space(12.0);

            // --- Upstream connection status (Iroh tunnel) ---
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .inner_margin(12.0)
                .corner_radius(6.0)
                .show(ui, |ui| {
                    ui.strong("Upstream Connection");
                    ui.add_space(4.0);

                    let iroh_state = self
                        .service_states
                        .get(&ServiceId::IrohTunnel)
                        .cloned()
                        .unwrap_or(ServiceState::Stopped);

                    let tunnel_connected = iroh_metrics.upstream_connected.unwrap_or(false);

                    ui.horizontal(|ui| {
                        let (color, label) = if iroh_state.is_running() && tunnel_connected {
                            (egui::Color32::from_rgb(80, 200, 120), "Connected")
                        } else if iroh_state.is_running() {
                            (egui::Color32::from_rgb(255, 200, 50), "Connecting...")
                        } else {
                            (egui::Color32::from_rgb(158, 158, 158), "Disconnected")
                        };
                        ui.colored_label(color, label);
                    });

                    if let Some(conns) = iroh_metrics.connections {
                        ui.label(
                            egui::RichText::new(format!("TCP connections: {}", conns))
                                .small()
                                .weak(),
                        );
                    }
                });

            ui.add_space(12.0);

            // --- Service status summary ---
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .inner_margin(12.0)
                .corner_radius(6.0)
                .show(ui, |ui| {
                    ui.strong("Services");
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        for svc in &[ServiceId::IrohTunnel, ServiceId::Translator] {
                            let state = self
                                .service_states
                                .get(svc)
                                .cloned()
                                .unwrap_or(ServiceState::Stopped);
                            let dot_color = match &state {
                                ServiceState::Running => egui::Color32::from_rgb(80, 200, 120),
                                ServiceState::Starting | ServiceState::Building => {
                                    egui::Color32::from_rgb(255, 200, 50)
                                }
                                ServiceState::Stopping => egui::Color32::from_rgb(255, 200, 50),
                                ServiceState::Stopped => egui::Color32::from_rgb(158, 158, 158),
                                ServiceState::Failed(_) => egui::Color32::from_rgb(255, 80, 80),
                            };
                            let (rect, _response) =
                                ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                            ui.painter()
                                .circle_filled(rect.center(), 4.0, dot_color);
                            ui.label(
                                egui::RichText::new(svc.display_name()).small(),
                            );
                            ui.add_space(12.0);
                        }
                    });
                });

            ui.add_space(16.0);

            // --- Quick Start button ---
            if !any_running {
                ui.vertical_centered(|ui| {
                    let button = egui::Button::new(
                        egui::RichText::new("Start Mining Services").size(16.0),
                    )
                    .min_size(egui::vec2(200.0, 40.0));
                    if ui.add(button).clicked() {
                        self.send_command(Command::StartAll);
                    }
                });
            }
        });
    }
}
