use eframe::egui;

use crate::app::EhashGui;
use crate::channels::SlotCommand;
use crate::types::{ServiceId, ServiceState};
use crate::ui::daemon_hud::DaemonMetrics;

impl EhashGui {
    pub fn render_mining_view(&mut self, ui: &mut egui::Ui) {
        let slot = self.active_slot;

        // Gather metrics from miner and related services
        let mujina_metrics = DaemonMetrics::parse_from_logs(ServiceId::Mujina, &self.log_buffer);
        let translator_metrics =
            DaemonMetrics::parse_from_logs(ServiceId::Translator, &self.log_buffer);
        let iroh_metrics =
            DaemonMetrics::parse_from_logs(ServiceId::IrohTunnel, &self.log_buffer);

        // Check if any miner services are running
        let any_running = [ServiceId::IrohTunnel, ServiceId::Translator, ServiceId::Mujina]
            .iter()
            .any(|svc| {
                self.service_states
                    .get(&(slot, *svc))
                    .map(|s| s.is_running())
                    .unwrap_or(false)
            });

        egui::ScrollArea::vertical().show(ui, |ui| {
            // --- Hashrate hero display ---
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .inner_margin(16.0)
                .corner_radius(8.0)
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        let hashrate_text = mujina_metrics
                            .hashrate
                            .clone()
                            .unwrap_or_else(|| "-- H/s".to_string());
                        ui.label(
                            egui::RichText::new(&hashrate_text)
                                .size(36.0)
                                .monospace()
                                .strong(),
                        );
                        ui.label(
                            egui::RichText::new("Hashrate")
                                .size(12.0)
                                .weak(),
                        );
                    });
                });

            ui.add_space(12.0);

            // --- Share counters + Difficulty row ---
            ui.horizontal(|ui| {
                // Shares card
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .inner_margin(12.0)
                    .corner_radius(6.0)
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.strong("Shares");
                            ui.add_space(4.0);
                            let accepted = mujina_metrics
                                .shares_accepted
                                .or(translator_metrics.shares_accepted)
                                .map(|n| format!("{}", n))
                                .unwrap_or_else(|| "--".to_string());
                            let rejected = mujina_metrics
                                .shares_rejected
                                .map(|n| format!("{}", n))
                                .unwrap_or_else(|| "--".to_string());
                            ui.horizontal(|ui| {
                                ui.colored_label(
                                    egui::Color32::from_rgb(80, 200, 120),
                                    format!("Accepted: {}", accepted),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.colored_label(
                                    egui::Color32::from_rgb(255, 80, 80),
                                    format!("Rejected: {}", rejected),
                                );
                            });
                        });
                    });

                ui.add_space(8.0);

                // Difficulty card
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .inner_margin(12.0)
                    .corner_radius(6.0)
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.strong("Difficulty");
                            ui.add_space(4.0);
                            let diff = mujina_metrics
                                .difficulty
                                .clone()
                                .unwrap_or_else(|| "--".to_string());
                            ui.label(egui::RichText::new(&diff).monospace());
                        });
                    });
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
                        .get(&(slot, ServiceId::IrohTunnel))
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

                    // Show remote node ID (truncated)
                    if let Some(remote_id) = self
                        .config
                        .slots
                        .get(slot)
                        .and_then(|s| s.iroh_remote_node_id.as_ref())
                    {
                        let truncated = if remote_id.len() > 16 {
                            format!("{}...{}", &remote_id[..8], &remote_id[remote_id.len() - 8..])
                        } else {
                            remote_id.clone()
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Remote: ").small().weak(),
                            );
                            ui.label(
                                egui::RichText::new(&truncated).small().monospace(),
                            );
                        });
                    } else {
                        ui.label(
                            egui::RichText::new("No remote node configured")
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
                        for svc in &[
                            ServiceId::IrohTunnel,
                            ServiceId::Translator,
                            ServiceId::Mujina,
                        ] {
                            let state = self
                                .service_states
                                .get(&(slot, *svc))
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
                            // Dot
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
                        egui::RichText::new("Quick Start").size(16.0),
                    )
                    .min_size(egui::vec2(160.0, 40.0));
                    if ui.add(button).clicked() {
                        self.send_command(SlotCommand::StartAll { slot });
                    }
                });
            }
        });
    }
}
